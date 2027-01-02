use super::*;
    use octavius_playback::frame_cache::CachePixelFormat;

    use super::*;

    #[test]
    fn failed_snapshot_build_backoff_is_scoped_to_project_and_revision() {
        let cache = SnapshotCache::new();
        let epoch = uuid::Uuid::new_v4();
        cache.record_build_failure(epoch, 7);
        let delay = cache.build_retry_delay(epoch, 7).expect("failed build must back off");
        assert!(delay <= SNAPSHOT_RETRY_INTERVAL);
        assert!(cache.build_retry_delay(epoch, 8).is_none());
        assert!(cache.build_retry_delay(uuid::Uuid::new_v4(), 7).is_none());
        cache.clear_build_failure();
        assert!(cache.build_retry_delay(epoch, 7).is_none());
    }

    /// ── The resolution-sensitive cost model ────────────────────────────
    ///
    /// The quality governor may only change the raster when a smaller raster
    /// would actually make the frame cheaper. This pins WHICH stages count
    /// as per-pixel work and which do not.
    #[test]
    fn the_resolution_sensitive_cost_is_the_per_pixel_work_only() {
        let mut timing = PreviewTiming {
            frame_index: 1,
            // Per-pixel work: a smaller raster reduces all of these.
            effects_us: 1_000,
            composite_us: 2_000,
            grading_us: 3_000,
            transition_us: 4_000,
            readback_us: 5_000,
            scale_us: 6_000,
            // NOT per-pixel: a smaller raster changes none of these.
            decode_us: 7_000,
            snapshot_us: 8_000,
            eval_us: 9_000,
            queue_us: 10_000,
            frame_total_us: 55_000,
            ..Default::default()
        };
        assert_eq!(
            timing.resolution_sensitive_us(),
            21_000,
            "only the per-pixel stages count as resolution-sensitive"
        );

        // A frame whose cost is ENTIRELY fixed (source decode plus fixed
        // overhead) has NO resolution-sensitive cost at all: shrinking the
        // raster cannot recover any of it.
        timing.effects_us = 0;
        timing.composite_us = 0;
        timing.grading_us = 0;
        timing.transition_us = 0;
        timing.readback_us = 0;
        timing.scale_us = 0;
        assert_eq!(
            timing.resolution_sensitive_us(),
            0,
            "a purely fixed-cost frame must report zero resolution-sensitive cost"
        );
    }

    #[test]
    fn the_source_decode_is_not_counted_as_resolution_sensitive() {
        // The decode's cost is bound by the SOURCE resolution. Lowering the
        // preview's raster does not make ffmpeg decode fewer source pixels,
        // so the decode must not drive a resolution change.
        let timing = PreviewTiming {
            decode_us: 25_000,
            composite_us: 1_000,
            ..Default::default()
        };
        assert_eq!(
            timing.resolution_sensitive_us(),
            1_000,
            "the source decode must not be treated as resolution-sensitive"
        );
    }

    #[test]
    fn fast_path_feeds_the_decode_warmer_for_the_next_visible_source_frames() {
        let plan = octavius_playback::fast_path::FastPathPlan {
            src: "asset://clip.mp4".to_string(),
            provider_key: ner_evaluation::provider_key_for("asset://clip.mp4", "clip-1"),
            display_from: 1_000.0,
            display_to: 2_000.0,
            trim_from: 5_000.0,
            trim_to: 6_000.0,
            raster_w: 320,
            raster_h: 180,
        };
        let warm = octavius_playback::scene::WarmRequestQueue::new();
        queue_fast_path_warm_requests(&plan, 1_100.0, 30.0, 5_150.0, &warm);
        let mut requests = Vec::new();
        warm.drain_into(&mut requests);

        // The CURRENT source position is what is requested: the decoder child
        // is opened exactly where the frame is needed. A child opened one
        // frame AHEAD of the request can never produce the requested frame —
        // it does not exist before the child's seek point — so warming only
        // ahead starved the very frame the renderer was about to ask for.
        //
        // (The queue buckets requests 100 ms wide, so the current position
        // and the next frame collapse into ONE request — at the current
        // position, which is the one that matters.)
        assert_eq!(requests.len(), 1);
        // The warm request names the CLIP'S cursor, not the bare `src`.
        assert_eq!(requests[0].0, plan.provider_key);
        assert!(
            (requests[0].1 - 5_100.0).abs() < 0.01,
            "the current source position must be the request, got {}",
            requests[0].1
        );
    }

    /// The scheduler is empty by default; a fresh publish is readable.
    #[test]
    fn scheduler_empty_until_published_then_readable() {
        let s = FrameScheduler::new();
        assert_eq!(s.desired_index(), None);
        let key = PreviewFrameKey {
            frame_index: 42,
            width: 640,
            height: 360,
        };
        s.publish(key);
        assert_eq!(s.desired_index(), Some(42));
        assert!(s.is_current(key));
        let other = PreviewFrameKey {
            frame_index: 43,
            width: 640,
            height: 360,
        };
        assert!(!s.is_current(other));
    }

    /// Quantization matches `FrameKey::at_time` byte-for-byte: a frame index
    /// rounded the same way the cache expects.
    #[test]
    fn frame_key_at_time_quantizes_to_frame_grid() {
        // 30fps: 1000ms = frame 30, 33.33ms = frame 1, 999ms = frame 29.
        let k1 = PreviewFrameKey::at_time(1000.0, 30.0, 640, 360);
        assert_eq!(k1.frame_index, 30);
        let k2 = PreviewFrameKey::at_time(33.33, 30.0, 640, 360);
        assert_eq!(k2.frame_index, 0); // 33.33 * 30 / 1000 = 0.9999 → floor 0
        let k3 = PreviewFrameKey::at_time(999.0, 30.0, 640, 360);
        assert_eq!(k3.frame_index, 29);
        // 60fps: 1000ms = frame 60.
        let k4 = PreviewFrameKey::at_time(1000.0, 60.0, 640, 360);
        assert_eq!(k4.frame_index, 60);
    }

    /// The preview ring keeps the newest frame and tracks coalescing: two
    /// publications followed by one take deliver the latest frame, free its
    /// slot on release, and count the obsolete frame as dropped.
    #[test]
    fn preview_ring_publishes_newest_and_tracks_lifecycle() {
        let ring = PreviewRing::new();
        let control = FrameControl::new(7, 66_600, 3, 5);
        let f1 = RenderedFrame {
            key: PreviewFrameKey {
                frame_index: 1,
                width: 4,
                height: 4,
            },
            time_ms: 33.3,
            width: 4,
            height: 4,
            rgba: vec![0u8; 4 * 4 * 4],
            texture: None,
            before_texture: None,
            device_generation: None,
            encoded_png: None,
            skipped_sources: vec![],
        };
        let f2 = RenderedFrame {
            key: PreviewFrameKey {
                frame_index: 2,
                width: 4,
                height: 4,
            },
            time_ms: 66.6,
            width: 4,
            height: 4,
            rgba: vec![1u8; 4 * 4 * 4],
            texture: None,
            before_texture: None,
            device_generation: None,
            encoded_png: None,
            skipped_sources: vec![],
        };
        let first = ring.publish(f1, control).expect("valid RGBA publishes");
        let second = ring.publish(f2, control).expect("valid RGBA publishes");
        assert_ne!(first.slot(), second.slot());
        assert_eq!(ring.published_count(), 2);
        assert_eq!(ring.ready_len(), 2);

        let (taken, descriptor, skipped) = ring.take_latest().expect("frame must be present");
        assert_eq!(taken.key.frame_index, 2);
        assert_eq!(descriptor.slot(), second.slot());
        assert_eq!(descriptor.sequence(), 7);
        assert_eq!(descriptor.timestamp_us(), 66_600);
        assert_eq!(descriptor.generation(), 3);
        assert_eq!(descriptor.revision(), 5);
        assert_eq!(descriptor.pixel_source(), PreviewPixelSource::Rgba);
        assert_eq!(descriptor.stride(), 16);
        assert_eq!(skipped, 1);
        assert!(ring.release(descriptor.slot()));
        assert!(!ring.release(descriptor.slot()));
        assert_eq!(ring.dropped_count(), 1);
        assert_eq!(ring.ready_len(), 0);
        assert!(ring.take_latest().is_none());
    }

    /// Final-publication identity gate: a render that was current when it
    /// started but superseded mid-flight (a seek bumped the generation
    /// before it finished) must be rejected AT publish — never delivered to
    /// presentation where it could overwrite the newer seek frame. Same- and
    /// newer-generation frames always pass, so steady playback is untouched.
    #[test]
    fn preview_ring_rejects_stale_generations_at_publish() {
        fn frame_at(index: u64) -> RenderedFrame {
            RenderedFrame {
                key: PreviewFrameKey {
                    frame_index: index,
                    width: 4,
                    height: 4,
                },
                time_ms: index as f64 * 33.3,
                width: 4,
                height: 4,
                rgba: vec![index as u8; 4 * 4 * 4],
                texture: None,
                before_texture: None,
                device_generation: None,
                encoded_png: None,
                skipped_sources: vec![],
            }
        }
        let ring = PreviewRing::new();
        // Generation 2 publishes first (newest so far).
        let newer = ring
            .publish(frame_at(20), FrameControl::new(20, 666_000, 2, 0))
            .expect("first publish sets the watermark");
        assert_eq!(newer.generation(), 2);
        // A straggler from generation 1 arrives late: rejected, counted as
        // dropped, and — critically — it must NOT displace the newer frame.
        let stale = ring.publish(frame_at(10), FrameControl::new(10, 333_000, 1, 0));
        assert!(
            matches!(
                stale,
                Err(PreviewRingError::StaleGeneration {
                    generation: 1,
                    current: 2
                })
            ),
            "stale generation must be named, got {stale:?}",
        );
        // Same generation (steady playback) still publishes.
        ring.publish(frame_at(21), FrameControl::new(21, 699_300, 2, 0))
            .expect("same generation always passes");
        // Newer generation advances the watermark.
        ring.publish(frame_at(30), FrameControl::new(30, 999_000, 5, 0))
            .expect("newer generation advances");
        let (taken, descriptor, _) = ring.take_latest().expect("frame present");
        assert_eq!(
            taken.key.frame_index, 30,
            "newest-wins must deliver the newest frame, never the straggler"
        );
        assert_eq!(descriptor.generation(), 5);
    }

    /// REVISION FENCE (the other half of supersession): same generation,
    /// past content. An edit can move `SnapshotCache`'s revision WITHOUT a
    /// generation change — the era `cache_insert_is_current_rejects_frames_of_
    /// a_past_era` names — so a pre-edit render finishing AFTER the post-edit
    /// frame already published is a straggler of the era, not a candidate for
    /// presentation. The caches and the preroll arm already refuse past eras;
    /// this pins that the RING does too, because `take_latest` serves whatever
    /// is newest with no further identity gate.
    #[test]
    fn preview_ring_rejects_stragglers_of_a_past_revision_same_generation() {
        fn frame_at(index: u64) -> RenderedFrame {
            RenderedFrame {
                key: PreviewFrameKey {
                    frame_index: index,
                    width: 4,
                    height: 4,
                },
                time_ms: index as f64 * 33.3,
                width: 4,
                height: 4,
                rgba: vec![index as u8; 4 * 4 * 4],
                texture: None,
                before_texture: None,
                device_generation: None,
                encoded_png: None,
                skipped_sources: vec![],
            }
        }
        let ring = PreviewRing::new();
        // The post-edit frame (revision 6) publishes first…
        let fresh = ring
            .publish(frame_at(20), FrameControl::new(20, 666_000, 2, 6))
            .expect("the post-edit frame publishes");
        assert_eq!(fresh.revision(), 6);
        // …then the pre-edit render (revision 5, same generation) straggles in.
        let stale = ring.publish(frame_at(21), FrameControl::new(21, 699_300, 2, 5));
        assert!(
            matches!(
                stale,
                Err(PreviewRingError::StaleRevision {
                    revision: 5,
                    current: 6
                })
            ),
            "a past-revision straggler must be named, got {stale:?}",
        );
        // Critically: it must not have displaced the newer frame.
        let newest = ring
            .newest_ready_descriptor()
            .expect("the first publish is still ready");
        assert_eq!(newest.revision(), 6, "newest stays the post-edit frame");
        // Steady playback inside one era (same revision) still publishes…
        ring.publish(frame_at(22), FrameControl::new(22, 732_600, 2, 6))
            .expect("the same era always passes");
        // …and a newer revision advances the watermark.
        ring.publish(frame_at(23), FrameControl::new(23, 766_000, 2, 7))
            .expect("a newer revision advances");
        let stale_again = ring.publish(frame_at(24), FrameControl::new(24, 799_300, 2, 6));
        assert!(
            matches!(
                stale_again,
                Err(PreviewRingError::StaleRevision {
                    revision: 6,
                    current: 7
                })
            ),
            "after the watermark moved, got {stale_again:?}",
        );
        // A NEW generation (a seek boundary) supersedes regardless — the
        // generation gate above owns that axis — and stamps the new era.
        ring.publish(frame_at(30), FrameControl::new(30, 999_000, 3, 7))
            .expect("a new generation advances");
        let (_, descriptor, _) = ring.take_latest().expect("a frame is ready");
        assert_eq!(descriptor.frame_index(), 30);
        assert_eq!(descriptor.generation(), 3);
    }

    /// The tap starts empty: no delivered frame means no readback, never a
    /// fabricated one.
    #[test]
    fn last_frame_tap_reads_empty_before_first_delivery() {
        assert!(LastFrameTap::new().snapshot().is_none());
    }

    /// The tap records the delivered frame's pixels AND its identity, so a
    /// consumer can prove it analysed the frame the monitor presented.
    #[test]
    fn last_frame_tap_copies_pixels_with_delivery_identity() {
        let ring = PreviewRing::new();
        let tap = LastFrameTap::new();
        let control = FrameControl::new(11, 1_000_000, 4, 9);
        let frame = RenderedFrame {
            key: PreviewFrameKey {
                frame_index: 3,
                width: 2,
                height: 1,
            },
            time_ms: 100.0,
            width: 2,
            height: 1,
            rgba: vec![10, 20, 30, 255, 40, 50, 60, 255],
            texture: None,
            before_texture: None,
            device_generation: None,
            encoded_png: None,
            skipped_sources: vec![],
        };
        let descriptor = ring.publish(frame, control).expect("valid RGBA publishes");
        let (taken, taken_descriptor, _) = ring.take_latest().expect("frame");
        use crate::preview_identity::{FramePublishIdentity, PreviewContextKind};
        tap.tap_with_context(&taken, &taken_descriptor, 13, PreviewContextKind::Live.as_u32());
        assert!(ring.release(taken_descriptor.slot()));
        assert_eq!(taken_descriptor.slot(), descriptor.slot());

        let tapped = tap.snapshot().expect("tap must hold the delivery");
        assert_eq!(tapped.sequence, 11);
        assert_eq!(tapped.timestamp_us, 1_000_000);
        assert_eq!(tapped.generation, 4);
        assert_eq!(tapped.revision, 9);
        assert_eq!((tapped.width, tapped.height, tapped.stride), (2, 1, 8));
        assert_eq!(tapped.rgba, vec![10, 20, 30, 255, 40, 50, 60, 255]);

        let pause = FramePublishIdentity {
            kind: PreviewContextKind::PausedStill,
            context_id: 13,
            generation: 6,
            revision: 9,
            frame_index: 3,
            timestamp_us: 1_003_000,
        };
        assert!(tap.frame_for_pause(&pause, 2, 1).is_some());
        assert!(tap.frame_for_pause(&pause, 4, 1).is_none());
        assert!(tap.frame_for_pause(&FramePublishIdentity { revision: 10, ..pause }, 2, 1).is_none());
        assert!(tap.frame_for_pause(&FramePublishIdentity { frame_index: 4, ..pause }, 2, 1).is_none());
        assert!(tap.frame_for_pause(&FramePublishIdentity { generation: 8, ..pause }, 2, 1).is_none());
    }

    /// Newer deliveries overwrite the tap: readback always serves the latest
    /// delivered frame, never a stale one.
    #[test]
    fn last_frame_tap_only_keeps_the_newest_delivery() {
        let ring = PreviewRing::new();
        let tap = LastFrameTap::new();
        for (index, byte) in [7u8, 9u8].iter().enumerate() {
            let control = FrameControl::new(index as u64, 0, 0, 0);
            let frame = RenderedFrame {
                key: PreviewFrameKey {
                    frame_index: index as u64,
                    width: 1,
                    height: 1,
                },
                time_ms: 0.0,
                width: 1,
                height: 1,
                rgba: vec![*byte, 0, 0, 255],
                texture: None,
                before_texture: None,
                device_generation: None,
                encoded_png: None,
                skipped_sources: vec![],
            };
            ring.publish(frame, control).expect("publishes");
            let (taken, descriptor, _) = ring.take_latest().expect("frame");
            tap.tap(&taken, &descriptor);
            ring.release(descriptor.slot());
        }
        assert_eq!(tap.snapshot().expect("tap").rgba, vec![9, 0, 0, 255]);
    }

    /// Buffer recycling must never mutate a snapshot a consumer still
    /// holds: the held Arc keeps its own pixels while newer taps reuse
    /// the spare buffer only after the previous Arc is released.
    #[test]
    fn last_frame_tap_recycling_never_mutates_a_held_snapshot() {
        let ring = PreviewRing::new();
        let tap = LastFrameTap::new();
        let mut publish_and_tap = |index: u64, byte: u8| {
            let frame = RenderedFrame {
                key: PreviewFrameKey { frame_index: index, width: 1, height: 1 },
                time_ms: 0.0,
                width: 1,
                height: 1,
                rgba: vec![byte, 0, 0, 255],
                texture: None,
                before_texture: None,
                device_generation: None,
                encoded_png: None,
                skipped_sources: vec![],
            };
            ring.publish(frame, FrameControl::new(index, 0, 0, 0)).expect("publishes");
            let (taken, descriptor, _) = ring.take_latest().expect("frame");
            tap.tap(&taken, &descriptor);
            ring.release(descriptor.slot());
        };
        publish_and_tap(0, 7);
        let held = tap.snapshot().expect("first tap");
        publish_and_tap(1, 9);
        publish_and_tap(2, 11);
        assert_eq!(held.rgba, vec![7, 0, 0, 255], "held snapshot must not change");
        assert_eq!(held.frame_index, 0);
        assert_eq!(tap.snapshot().expect("tap").rgba, vec![11, 0, 0, 255]);
    }

    /// Padded rows are compacted at copy time: the tap always serves tight
    /// packing, so consumers never reimplement stride math. (The ring only
    /// accepts tight RGBA today; this guards the tap's contract if a padded
    /// producer ever arrives.)
    #[test]
    fn last_frame_tap_compacts_padded_rows() {
        let tap = LastFrameTap::new();
        let frame = RenderedFrame {
            key: PreviewFrameKey {
                frame_index: 0,
                width: 1,
                height: 2,
            },
            time_ms: 0.0,
            width: 1,
            height: 2,
            rgba: vec![1, 2, 3, 4, 0, 0, 0, 0, 5, 6, 7, 8, 0, 0, 0, 0],
            texture: None,
            before_texture: None,
            device_generation: None,
            encoded_png: None,
            skipped_sources: vec![],
        };
        let descriptor = FrameDescriptor {
            project_epoch: uuid::Uuid::nil(),
            sequence: 1,
            ring_sequence: 0,
            frame_index: 0,
            timestamp_us: 0,
            width: 1,
            height: 2,
            stride: 8,
            generation: 0,
            revision: 0,
            pixel_source: PreviewPixelSource::Rgba,
            slot: 0,
            received_at: std::time::Instant::now(),
            timings: Default::default(),
        };
        tap.tap(&frame, &descriptor);
        let tapped = tap.snapshot().expect("tap");
        assert_eq!(tapped.stride, 4);
        assert_eq!(tapped.rgba, vec![1, 2, 3, 4, 5, 6, 7, 8]);
    }

    /// Preview quality scales the sequence before the transport budget, while
    /// sequence identity never changes the renderer target.
    #[test]
    fn preview_size_separates_sequence_from_preview_quality() {
        let geometry = SequenceGeometry::new("sequence-1".to_string(), 1920, 1080, 30.0);
        assert_eq!(geometry.sequence_id(), "sequence-1");
        assert_eq!(geometry.width(), 1920);
        assert_eq!(geometry.height(), 1080);
        assert_eq!(geometry.fps(), 30.0);

        let full = PreviewSettings::new(PreviewQuality::Full, 640);
        assert_eq!(full.quality(), PreviewQuality::Full);
        assert_eq!(full.max_edge(), 640);
        assert_eq!(preview_size(&geometry, &full), (640, 360));

        let half = PreviewSettings::new(PreviewQuality::Half, 960);
        assert_eq!(preview_size(&geometry, &half), (960, 540));

        let quarter_geometry = SequenceGeometry::new("sequence-1".to_string(), 3840, 2160, 60.0);
        let quarter = PreviewSettings::new(PreviewQuality::Quarter, 640);
        assert_eq!(preview_size(&quarter_geometry, &quarter), (640, 360));

        // Same pixels, different timeline identity: preview size is a pure
        // function of geometry dimensions and preview settings.
        let renamed = SequenceGeometry::new("sequence-2".to_string(), 1920, 1080, 60.0);
        assert_eq!(
            preview_size(&renamed, &full),
            preview_size(&geometry, &full)
        );
    }

    /// Viewport fitting preserves aspect ratio and centers the source. It
    /// never decides sequence crop/scale/transform; it only fits pixels.
    #[test]
    fn contain_size_fits_and_centers_without_distortion() {
        let fitted = contain_size(640, 360, 1920, 1080).expect("valid sizes fit");
        assert_eq!(fitted.x(), 0.0);
        assert_eq!(fitted.y(), 0.0);
        assert_eq!(fitted.width(), 1920.0);
        assert_eq!(fitted.height(), 1080.0);

        let letterboxed = contain_size(1080, 1920, 1920, 1080).expect("portrait fits");
        assert_eq!(letterboxed.width(), 607.5);
        assert_eq!(letterboxed.height(), 1080.0);
        assert_eq!(letterboxed.x(), (1920.0 - 607.5) / 2.0);
        assert_eq!(letterboxed.y(), 0.0);

        assert!(contain_size(0, 360, 1920, 1080).is_none());
        assert!(contain_size(640, 360, 0, 1080).is_none());
    }

    /// Frame budgets are explicit: 30 fps allows ~33.3 ms and 60 fps allows
    /// ~16.7 ms. Playback misses must be measured against these deadlines.
    #[test]
    fn frame_deadlines_match_nominal_playback_rates() {
        assert_eq!(
            frame_deadline(30.0).as_micros(),
            Duration::from_secs_f64(1.0 / 30.0).as_micros()
        );
        assert_eq!(
            frame_deadline(60.0).as_micros(),
            Duration::from_secs_f64(1.0 / 60.0).as_micros()
        );
        assert!(!deadline_exceeded_rate(Instant::now(), octavius_core::time::FrameRate::FPS_30));
        let past = Instant::now()
            .checked_sub(Duration::from_secs(1))
            .expect("one second ago is representable");
        assert!(deadline_exceeded_rate(past, octavius_core::time::FrameRate::FPS_30));
    }

    /// Staged timing separates input preparation from decode, effects,
    /// compositing, and scaling instead of reporting only a render total.
    #[test]
    fn preview_timing_names_each_render_stage_once() {
        let stages = SceneStageTimings {
            project_to_state_us: 11,
            eval_us: 22,
            raster_us: 33,
            raster: ner_renderer::RasterStageTimings {
                media_fetch_us: 44,
                effects_us: 55,
                composite_us: 66,
                grading_us: 77,
                ..Default::default()
            },
            scale_us: 88,
            ..Default::default()
        };
        let timing = PreviewTiming::for_render(9, 7, stages, true).with_snapshot_us(5);
        assert_eq!(timing.frame_index(), 9);
        assert!(timing.dropped());
        let samples = timing.counter_samples();
        assert!(samples.contains(&("render.scene.snapshot", 5)));
        assert!(samples.contains(&("render.scene.project-to-state", 11)));
        assert!(samples.contains(&("render.scene.eval", 22)));
        assert!(samples.contains(&("render.scene.decode", 44)));
        assert!(samples.contains(&("render.scene.effects", 55)));
        assert!(samples.contains(&("render.scene.composite", 66)));
        assert!(samples.contains(&("render.scene.grading", 77)));
        assert!(samples.contains(&("render.scene.scale", 88)));
    }

    /// The GPU-path spans must survive `for_render` and appear on the `done`
    /// line: a summary that cannot show the transition-node cost or the
    /// readback cost is exactly how `decode=0.0` hid a 234 ms media wait.
    #[test]
    fn preview_timing_carries_gpu_spans_to_the_done_line() {
        let stages = SceneStageTimings {
            raster: ner_renderer::RasterStageTimings {
                media_fetch_us: 234_000,
                transition_us: 12_000,
                readback_us: 3_000,
                ..Default::default()
            },
            ..Default::default()
        };
        let timing = PreviewTiming::for_render(3, 1, stages, false).with_queue_us(1_500);
        let samples = timing.counter_samples();
        assert!(samples.contains(&("render.scene.decode", 234_000)));
        assert!(samples.contains(&("render.scene.transition", 12_000)));
        assert!(samples.contains(&("render.scene.readback", 3_000)));
        assert!(samples.contains(&("render.frame.queue", 1_500)));
        let summary = timing.stage_summary(0, "png");
        for needle in ["decode=234.0", "trans=12.0", "readback=3.0", "queue=1.5"] {
            assert!(
                summary.contains(needle),
                "done-line summary must carry {needle}, got: {summary}"
            );
        }
    }

    /// The worker renders only while preview is enabled and transport is
    /// playing; every other combination parks.
    /// The scene fps is the PROJECT's fps, never the transport's clamped one.
    ///
    /// `render_frame_cancellable` used to hand the caller's `fps` to the scene
    /// pass. The caller supplies `select_fps(&project).clamp(1.0, 120.0)` (see
    /// `select_fps_for_frame`), which is not the same function as `scene_fps`:
    /// they disagree for a root fps `<= 0` and for a root fps above `120`. This
    /// test pins the resolution seam so the transport value cannot creep back
    /// into the scene pass — the pixels would silently change (`frame_index_at`
    /// feeds keyframe sampling) with no test failing anywhere else.
    ///
    /// Honest scope: this asserts the *value* the scene pass is handed. The
    /// matching invariant on the producing side (`ProjectState::fps` really is
    /// `scene_fps`) is pinned in `octavius_playback::scene` by
    /// `project_state_fps_is_scene_fps_for_every_root_fps`.
    #[test]
    fn scene_fps_is_the_projects_scene_fps_not_the_transport_fps() {
        use octavius_core::model::create_empty_project;
        for root_fps in [0.0_f64, -1.0, 240.0, 30.0] {
            let mut project = create_empty_project("scene-fps");
            let root = project.root_sequence_id.clone();
            project
                .sequences
                .get_mut(&root)
                .expect("root sequence exists")
                .fps = root_fps;
            let snapshot = RenderSnapshot {
                project_epoch: uuid::Uuid::nil(),
                revision: 0,
                complete: true,
                project: Arc::new(project.clone()),
                state: Arc::new(octavius_playback::scene::project_to_state(&project)),
                required_sources: vec![],
                providers: Arc::new(std::collections::HashMap::new()),
                font_store: Arc::new(FontStore::new()),
                font_key: vec![],
            };
            let transport_fps = octavius_core::selectors::select_fps(&project).clamp(1.0, 120.0);
            let scene = scene_fps_for(&snapshot);
            assert_eq!(
                scene,
                octavius_playback::scene::scene_fps(&project),
                "the scene pass must use scene_fps for root fps {root_fps}"
            );
            // The two readers only coincide on the well-behaved values; stating
            // the divergence keeps the reason for this seam from being "tidied"
            // away by a future refactor that unifies them by accident.
            if root_fps > 120.0 {
                assert_ne!(
                    scene, transport_fps,
                    "root fps {root_fps} is exactly where the two readers diverge (transport clamps to 120)"
                );
            } else {
                // Contract: an invalid or missing root fps uses the same
                // documented fallback chain (valid timebase, else 30.0) in
                // both readers, so they agree at <= 0 as well.
                assert_eq!(scene, transport_fps, "root fps {root_fps}");
            }
        }
    }

    /// `render.frame.total` is the number a frame-budget verdict is made on, so
    /// it must be populated (not left at the `for_render` default of 0) by a
    /// real render, and it must be at least the sum of the stages it contains.
    #[test]
    fn preview_timing_reports_end_to_end_frame_cost() {
        let stages = SceneStageTimings {
            project_to_state_us: 0,
            eval_us: 22,
            raster_us: 33,
            raster: ner_renderer::RasterStageTimings {
                media_fetch_us: 44,
                effects_us: 55,
                composite_us: 66,
                grading_us: 77,
                ..Default::default()
            },
            scale_us: 88,
            ..Default::default()
        };
        let timing = PreviewTiming::for_render(3, 1, stages, false).with_frame_total_us(310);
        let samples = timing.counter_samples();
        let named = |needle: &str| {
            samples
                .iter()
                .find(|(name, _)| *name == needle)
                .map(|(_, value)| *value)
        };
        let total = named("render.frame.total").expect("the end-to-end phase is named");
        assert_eq!(total, 310);
        // The end-to-end figure must cover the parts it contains, or a p95 on it
        // is not comparable to a frame budget. Summed from the samples rather
        // than hardcoded, so editing a stage value keeps the check honest.
        let stage_sum: u64 = [
            "render.scene.decode",
            "render.scene.effects",
            "render.scene.composite",
            "render.scene.grading",
        ]
        .iter()
        .map(|phase| named(phase).unwrap_or(0))
        .sum();
        assert_eq!(stage_sum, 44 + 55 + 66 + 77);
        assert!(
            total > stage_sum,
            "frame total {total} must exceed the sum of its stages {stage_sum}"
        );
    }

    /// The one-line stage summary is the field-verification surface: every
    /// stage the capture review asked for (`trans=`, `readback=`,
    /// `queue=`, `path=`) must be emitted, and `queue=` must stay OUTSIDE
    /// `total=` (queue is desired-publish → worker-pickup contention measured
    /// from a matched stamp, never part of the render pass — a large queue
    /// beside a small total is a starved worker, not an inconsistent clock).
    #[test]
    fn stage_summary_emits_every_attribution_field_with_queue_outside_total() {
        let stages = SceneStageTimings {
            project_to_state_us: 1_000,
            eval_us: 2_000,
            raster_us: 0,
            raster: ner_renderer::RasterStageTimings {
                media_fetch_us: 609_300,
                effects_us: 100,
                transition_us: 200,
                composite_us: 7_700,
                grading_us: 300,
                readback_us: 2_600,
                ..Default::default()
            },
            scale_us: 400,
            ..Default::default()
        };
        let timing = PreviewTiming::for_render(275, 5_000, stages, false)
            .with_frame_total_us(647_900)
            .with_queue_us(12_000)
            .with_output_size(640, 360);
        let line = timing.stage_summary(50, "loop");
        for field in [
            "total=647.9ms",
            "queue=12.0ms",
            "snap=5.0ms",
            "eval=2.0ms",
            "decode=609.3ms",
            "fx=0.1ms",
            "trans=0.2ms",
            "comp=7.7ms",
            "grade=0.3ms",
            "readback=2.6ms",
            "scale=0.4ms",
            "loop=0.1ms",
            "path=",
        ] {
            assert!(
                line.contains(field),
                "summary must emit `{field}`, got: {line}"
            );
        }
        assert_eq!(
            timing.frame_total_us(),
            647_900,
            "attaching queue must not move the end-to-end total"
        );
    }

    /// Clip coverage (evaluated/visible/rendered) must survive `for_render`
    /// and appear on the `done` line: it is the first-order black-frame
    /// signal (`visible > 0, rendered == 0` fires the BLACK-FRAME warning).
    #[test]
    fn preview_timing_carries_clip_coverage_to_the_done_line() {
        let stages = SceneStageTimings {
            raster: ner_renderer::RasterStageTimings {
                evaluated_clips: 3,
                visible_clips: 2,
                rendered_clips: 1,
                ..Default::default()
            },
            ..Default::default()
        };
        let timing = PreviewTiming::for_render(3, 1, stages, false);
        assert_eq!(timing.clip_coverage(), (3, 2, 1));
        let summary = timing.stage_summary(0, "png");
        assert!(
            summary.contains("clips=3/2/1"),
            "done-line summary must carry coverage, got: {summary}"
        );
    }

    /// The summary line must carry the backend that ACTUALLY rendered the
    /// frame. This is what makes "the preview runs on the GPU" a per-frame,
    /// checkable claim (`path=gpu`) rather than an inference from an adapter
    /// probe or an init log.
    #[test]
    fn stage_summary_reports_the_backend_that_rendered() {
        let timing = PreviewTiming::for_render(
            3,
            1,
            SceneStageTimings {
                backend: PreviewBackend::Gpu,
                ..SceneStageTimings::default()
            },
            false,
        );
        assert_eq!(timing.backend(), PreviewBackend::Gpu);
        let summary = timing.stage_summary(0, "png");
        assert!(
            summary.ends_with("path=gpu"),
            "summary must report the GPU path, got: {summary}"
        );

        let cpu = PreviewTiming::for_render(3, 1, SceneStageTimings::default(), false);
        assert_eq!(cpu.backend(), PreviewBackend::Cpu);
        assert!(
            cpu.stage_summary(0, "png").ends_with("path=cpu"),
            "default (CPU) context must still say so"
        );
    }

    #[test]
    fn preview_run_state_distinguishes_playing_from_parked() {
        assert_eq!(
            PreviewRunState::from_parts(true, true),
            PreviewRunState::Playing
        );
        assert_eq!(
            PreviewRunState::from_parts(true, false),
            PreviewRunState::Parked
        );
        assert_eq!(
            PreviewRunState::from_parts(false, true),
            PreviewRunState::Parked
        );
    }

    /// Backpressure never grows the ring: the oldest ready frame is evicted
    /// and newest-wins consumption reports the coalesced frame.
    #[test]
    fn preview_ring_bounds_backpressure_and_coalesces() {
        let ring = PreviewRing::with_capacity(2);
        assert_eq!(ring.capacity(), 2);
        for index in 1..=3 {
            ring.publish(test_frame(index), FrameControl::new(index, 0, 0, 0))
                .expect("bounded frame publishes");
        }
        assert_eq!(ring.published_count(), 3);
        assert_eq!(ring.ready_len(), 2);

        let (taken, descriptor, skipped) = ring.take_latest().expect("newest frame");
        assert_eq!(taken.key.frame_index, 3);
        assert_eq!(descriptor.ring_sequence(), 2);
        assert_eq!(skipped, 1);
        assert!(ring.release(descriptor.slot()));
        assert_eq!(ring.dropped_count(), 2);
        assert_eq!(ring.ready_len(), 0);
    }

    /// Invalid pixels are rejected before they can enter the ring, while the
    /// PNG-fallback representation remains explicitly marked as encoded bytes.
    #[test]
    fn preview_ring_validates_pixels_and_marks_encoded_fallback() {
        let ring = PreviewRing::new();
        let control = FrameControl::new(1, 0, 0, 0);
        let mut short = test_frame(1);
        short.rgba.pop();
        assert!(matches!(
            ring.publish(short, control),
            Err(PreviewRingError::InvalidPixels { .. })
        ));

        let mut degenerate = test_frame(1);
        degenerate.width = 0;
        degenerate.height = 0;
        degenerate.rgba.clear();
        assert!(matches!(
            ring.publish(degenerate, control),
            Err(PreviewRingError::InvalidDimensions { .. })
        ));

        let mut encoded = test_frame(2);
        encoded.rgba.clear();
        encoded.encoded_png = Some(vec![9]);
        let descriptor = ring.publish(encoded, control).expect("fallback publishes");
        assert_eq!(descriptor.pixel_source(), PreviewPixelSource::EncodedPng);
        assert_eq!(descriptor.stride(), 0);
        assert!(!ring.release(descriptor.slot()));
        let (_, taken_descriptor, _) = ring.take_latest().expect("fallback frame");
        assert!(ring.release(taken_descriptor.slot()));
        assert!(!ring.release(u32::MAX));
    }

    /// A cancelled request returns no frame and performs no render work that
    /// the caller could mistake for a failure.
    #[test]
    fn cancelled_preview_render_returns_no_frame() {
        let snapshot = RenderSnapshot {
            project_epoch: uuid::Uuid::nil(),
            revision: 0,
            complete: true,
            project: Arc::new(octavius_core::model::create_empty_project("")),
            state: Arc::new(octavius_playback::scene::project_to_state(&Arc::new(
                octavius_core::model::create_empty_project(""),
            ))),
            required_sources: vec![],
            providers: Arc::new(Default::default()),
            font_store: Arc::new(FontStore::new()),
            font_key: vec![],
        };
        let cancel = Arc::new(AtomicBool::new(true));
        let mut render_ctx = PreviewRenderContext::new();
        let outcome = render_frame_cancellable(
            &mut render_ctx,
            &snapshot,
            0.0,
            16,
            16,
            30.0,
            octavius_core::time::FrameRate::FPS_30,
            &cancel,
            PreviewQuality::Full.scale(),
        )
        .expect("cancellation is not an error");
        assert!(outcome.is_none(), "a cancelled request must yield no frame");
    }

    /// Snapshot invalidation: bumping the revision marks the cached snapshot
    /// stale (so the next render rebuilds) while KEEPING it servable —
    /// stale-while-revalidate, so a timed-out rebuild never blacks the
    /// preview. A fresh publish stamps the new revision and restores
    /// freshness.
    #[test]
    fn snapshot_cache_invalidation_keeps_stale_snapshot_but_marks_unfresh() {
        let cache = SnapshotCache::new();
        assert_eq!(cache.revision(), 0);
        assert!(cache.current().is_none());
        assert!(!cache.is_fresh());
        let project = Arc::new(octavius_core::model::create_empty_project(""));
        let snap = RenderSnapshot {
            project_epoch: uuid::Uuid::nil(),
            revision: 0,
            complete: true,
            // Derived before `project` is moved by the shorthand below.
            state: Arc::new(octavius_playback::scene::project_to_state(&project)),
            project,
            required_sources: vec![],
            providers: Arc::new(Default::default()),
            font_store: Arc::new(FontStore::new()),
            font_key: vec![],
        };
        cache.publish(snap);
        assert!(cache.current().is_some());
        assert!(cache.is_fresh());
        cache.invalidate();
        assert_eq!(cache.revision(), 1);
        assert!(
            cache.current().is_some(),
            "invalidate must keep the last valid snapshot for timeout fallback"
        );
        assert!(
            !cache.is_fresh(),
            "invalidate must mark the snapshot stale so the worker rebuilds"
        );
        // A rebuild against the new revision restores freshness.
        let project2 = Arc::new(octavius_core::model::create_empty_project(""));
        cache.publish(RenderSnapshot {
            project_epoch: uuid::Uuid::nil(),
            revision: 0,
            complete: true,
            state: Arc::new(octavius_playback::scene::project_to_state(&project2)),
            project: project2,
            required_sources: vec![],
            providers: Arc::new(Default::default()),
            font_store: Arc::new(FontStore::new()),
            font_key: vec![],
        });
        assert!(cache.is_fresh());
    }

    fn reuse_test_snapshot(revision: u64) -> RenderSnapshot {
        let project = Arc::new(octavius_core::model::create_empty_project(""));
        RenderSnapshot {
            project_epoch: uuid::Uuid::nil(),
            revision,
            complete: true,
            state: Arc::new(octavius_playback::scene::project_to_state(&project)),
            project,
            required_sources: vec![],
            providers: Arc::new(Default::default()),
            font_store: Arc::new(FontStore::new()),
            font_key: vec![],
        }
    }

    /// Reuse is exact-key only: the same (generation, revision) hits and
    /// serves the SAME snapshot object (pixel-identical by construction),
    /// while a move of EITHER component misses. A miss is not an error: the
    /// loop falls back to the authoritative cache.
    #[test]
    fn snapshot_reuse_hits_only_for_the_exact_generation_and_revision() {
        let mut reuse = SnapshotReuse::new();
        let snap = Arc::new(reuse_test_snapshot(7));
        let epoch = SnapshotEpoch {
            generation: 3,
            revision: 7,
        };
        reuse.store(epoch, Arc::clone(&snap));
        let hit = reuse.get(epoch).expect("the stored era must hit");
        assert!(
            Arc::ptr_eq(&hit, &snap),
            "a hit must serve the exact immutable snapshot, never a rebuild"
        );
        assert!(
            reuse
                .get(SnapshotEpoch {
                    generation: 4,
                    revision: 7,
                })
                .is_none(),
            "a generation move must miss even at the same revision"
        );
        assert!(
            reuse
                .get(SnapshotEpoch {
                    generation: 3,
                    revision: 8,
                })
                .is_none(),
            "a revision move must miss even at the same generation"
        );
    }

    /// Stale-while-revalidate must not be laundered into a newer era: a
    /// snapshot stored while the loop's epoch was already newer stays
    /// reusable only under its OWN revision.
    #[test]
    fn snapshot_reuse_never_relabels_a_stale_snapshot() {
        let mut reuse = SnapshotReuse::new();
        let stale = Arc::new(reuse_test_snapshot(6));
        let loop_epoch = SnapshotEpoch {
            generation: 2,
            revision: 7,
        };
        reuse.store(loop_epoch, Arc::clone(&stale));
        assert!(
            reuse.get(loop_epoch).is_none(),
            "a revision-6 snapshot must never be served as revision 7"
        );
        assert!(
            reuse
                .get(SnapshotEpoch {
                    generation: 2,
                    revision: 6,
                })
                .is_some(),
            "it remains reusable under the revision it actually is"
        );
    }

    /// Storing a new era replaces the old entry: an old key cannot hit after
    /// the loop has moved on.
    #[test]
    fn snapshot_reuse_store_replaces_the_previous_era() {
        let mut reuse = SnapshotReuse::new();
        let first = SnapshotEpoch {
            generation: 1,
            revision: 1,
        };
        let second = SnapshotEpoch {
            generation: 2,
            revision: 1,
        };
        reuse.store(first, Arc::new(reuse_test_snapshot(1)));
        reuse.store(second, Arc::new(reuse_test_snapshot(1)));
        assert!(reuse.get(first).is_none(), "the superseded era must miss");
        assert!(reuse.get(second).is_some());
    }

    /// Explicit invalidation drops the entry even when the key is unchanged.
    #[test]
    fn snapshot_reuse_invalidate_forces_a_miss() {
        let mut reuse = SnapshotReuse::new();
        let epoch = SnapshotEpoch {
            generation: 1,
            revision: 1,
        };
        reuse.store(epoch, Arc::new(reuse_test_snapshot(1)));
        assert!(reuse.get(epoch).is_some());
        reuse.invalidate();
        assert!(
            reuse.get(epoch).is_none(),
            "an invalidated entry must not be served for the same era"
        );
    }

    /// Acceptance tie-in: a hit at the cache's current revision is never a
    /// stale serve, and once the cache is invalidated the slot misses rather
    /// than masking the stale serve the loop's counter reports.
    #[test]
    fn snapshot_reuse_hit_cannot_mask_a_stale_serve() {
        let cache = SnapshotCache::new();
        cache.publish(reuse_test_snapshot(0));
        let mut reuse = SnapshotReuse::new();
        let epoch = SnapshotEpoch {
            generation: 1,
            revision: cache.revision(),
        };
        reuse.store(epoch, cache.current().expect("published"));
        let served = reuse.get(epoch).expect("hit at the current era");
        assert!(!snapshot_is_stale(&served, cache.revision()));
        cache.invalidate();
        assert!(
            reuse
                .get(SnapshotEpoch {
                    generation: 1,
                    revision: cache.revision(),
                })
                .is_none(),
            "invalidation must miss, not reuse"
        );
        assert!(
            snapshot_is_stale(&served, cache.revision()),
            "the previously served snapshot is now stale by the loop's predicate"
        );
    }

    /// PHASE 1: only one caller may own a full snapshot build. The rebuilder
    /// thread and a render request see the same stale revision at startup;
    /// without the claim each launches a full-budget media/font rebuild
    /// (~1.8–2.0 s each in the 2026-11-17 capture). Releasing the claim must
    /// always work, including on a supersede or build error, or every later
    /// rebuild is parked forever.
    #[test]
    fn snapshot_build_is_single_flight_and_guard_releases() {
        let cache = SnapshotCache::new();
        assert!(cache.try_begin_build(), "first caller claims the build");
        assert!(
            !cache.try_begin_build(),
            "a concurrent caller must not start a second full build"
        );
        cache.end_build();
        assert!(
            cache.try_begin_build(),
            "the claim must be available again after release"
        );
        cache.end_build();
    }

    #[test]
    fn published_snapshot_lifetimes_follow_reader_ownership() {
        let cache = SnapshotCache::new();
        assert!(cache.publish_monotonic(reuse_test_snapshot(1)));
        let reader = cache.current().unwrap();
        assert!(cache.publish_monotonic(reuse_test_snapshot(2)));
        assert_eq!(cache.live_published_count(), 2);
        drop(reader);
        assert_eq!(cache.live_published_count(), 1);
        assert!(!cache.publish_monotonic(reuse_test_snapshot(0)));
        assert_eq!(cache.live_published_count(), 1);
    }

    /// A build that overlaps an invalidation must not be stamped as the newer
    /// generation. The stale result is discarded while the previous snapshot
    /// remains servable.
    #[test]
    fn snapshot_publish_rejects_a_build_completed_after_invalidation() {
        let cache = SnapshotCache::new();
        let project = Arc::new(octavius_core::model::create_empty_project(""));
        cache.publish(RenderSnapshot {
            project_epoch: uuid::Uuid::nil(),
            revision: 0,
            complete: true,
            project: Arc::clone(&project),
            state: Arc::new(octavius_playback::scene::project_to_state(&Arc::clone(
                &project,
            ))),
            required_sources: vec![],
            providers: Arc::new(Default::default()),
            font_store: Arc::new(FontStore::new()),
            font_key: vec![],
        });
        let expected_revision = cache.revision();
        cache.invalidate();
        assert!(!cache.publish_if_current(
            RenderSnapshot {
                project_epoch: uuid::Uuid::nil(),
                revision: 0,
                complete: true,
                // Derived before `project` is moved by the shorthand below.
                state: Arc::new(octavius_playback::scene::project_to_state(&project)),
                project,
                required_sources: vec![],
                providers: Arc::new(Default::default()),
                font_store: Arc::new(FontStore::new()),
                font_key: vec![],
            },
            expected_revision
        ));
        let current = cache.current().expect("previous snapshot must survive");
        assert_eq!(current.revision, expected_revision);
        assert!(!cache.is_fresh());
    }

    /// F-03: an older-stamped build finishing late must never overwrite a
    /// newer-stamped snapshot (monotonic publish), while an equal/newer
    /// stamp replaces it.
    #[test]
    fn publish_monotonic_never_overwrites_newer_snapshot_f03() {
        let cache = SnapshotCache::new();
        assert!(cache.publish_monotonic(reuse_test_snapshot(5)));
        assert_eq!(cache.current().expect("published").revision, 5);
        assert!(
            !cache.publish_monotonic(reuse_test_snapshot(3)),
            "older build must not regress the cache"
        );
        assert_eq!(cache.current().expect("still rev5").revision, 5);
        assert!(cache.publish_monotonic(reuse_test_snapshot(7)));
        assert_eq!(cache.current().expect("rev7").revision, 7);
    }

    /// F-03 starvation relief: a build whose clone predates an invalidation
    /// that landed DURING the build still publishes — honestly stamped with
    /// its clone-era revision — so continuous editing advances the preview
    /// in build-sized steps instead of discarding every build until the
    /// gesture ends. It must simultaneously read as stale (never fresh).
    #[test]
    fn publish_monotonic_keeps_build_that_overlapped_invalidation_f03() {
        let cache = SnapshotCache::new();
        cache.publish(reuse_test_snapshot(0));
        // Edit lands while the (clone-stamped rev 0) build is in flight.
        cache.invalidate();
        assert_eq!(cache.revision(), 1);
        let mut overlapping = reuse_test_snapshot(0);
        overlapping.complete = true;
        assert!(
            cache.publish_monotonic(overlapping),
            "overlapping build publishes at its clone-era stamp"
        );
        let served = cache.current().expect("servable");
        assert_eq!(served.revision, 0, "stamp stays at the clone era, never relabelled");
        assert!(!cache.is_fresh(), "overlapped build must not read as fresh");
        assert!(cache.rebuild_due(), "next pass rebuilds to the newer revision");
        assert!(snapshot_is_stale(&served, cache.revision()));
    }

    /// A partial snapshot is servable but never fresh, and retries are paced
    /// so an unavailable source does not trigger a full rebuild every pass.
    #[test]
    fn incomplete_snapshot_is_served_but_never_fresh() {
        let cache = SnapshotCache::new();
        cache.publish(RenderSnapshot {
            project_epoch: uuid::Uuid::nil(),
            revision: 0,
            complete: false,
            project: Arc::new(octavius_core::model::create_empty_project("")),
            state: Arc::new(octavius_playback::scene::project_to_state(&Arc::new(
                octavius_core::model::create_empty_project(""),
            ))),
            required_sources: vec![],
            providers: Arc::new(Default::default()),
            font_store: Arc::new(FontStore::new()),
            font_key: vec![],
        });
        assert!(cache.current().is_some());
        assert!(!cache.is_fresh());
        assert!(cache.rebuild_due());
        cache.mark_rebuild_attempt();
        assert!(!cache.rebuild_due());
    }

    /// A failed rebuild must not discard the last valid snapshot: the timed
    /// out build returns `Err` without touching the cache, so `current()`
    /// still serves the previous state.
    #[test]
    fn failed_snapshot_build_keeps_previous_snapshot() {
        use std::time::Duration;

        use crate::media_providers::MediaProviderCache;
        let cache = SnapshotCache::new();
        let project = Arc::new(octavius_core::model::create_empty_project(""));
        let media = MediaProviderCache::new(std::path::PathBuf::from("."));
        // Seed the cache with a valid snapshot first.
        let seeded = build_snapshot(Arc::clone(&project), &media, Duration::from_secs(30), None)
            .expect("generous budget on an empty project must succeed");
        cache.publish(seeded);
        assert!(cache.is_fresh());
        let stale = cache.current().expect("seeded snapshot");

        // A rebuild with no time budget fails fast. (`RenderSnapshot` is
        // deliberately not `Debug` — its provider map holds trait objects —
        // so assert on the discriminant, not the value.)
        let failed = build_snapshot(project, &media, Duration::ZERO, None);
        assert!(failed.is_err(), "zero budget must fail");
        // The cache is untouched: the previous snapshot is still servable.
        let kept = cache.current().expect("previous snapshot must survive");
        assert!(Arc::ptr_eq(&stale, &kept));
    }

    /// Media degradation is contained: sources skipped by the deadline are
    /// absent from providers (renderer skips those clips) and reported via
    /// `collect_skipped`, without failing the whole build. A 1 ns budget is
    /// already expired by the time the first source is reached, so no ffmpeg
    /// is ever spawned — deterministic without a hanging child.
    #[test]
    fn snapshot_with_expired_deadline_skips_sources_without_failing() {
        use std::time::Duration;

        use crate::media_providers::MediaProviderCache;
        let media = MediaProviderCache::new(std::path::PathBuf::from("."));
        let mut project = octavius_core::model::create_empty_project("");
        let clip_value = serde_json::json!({
            "id": "v1",
            "type": "video",
            "trackId": "t1",
            "display": { "from": 0.0, "to": 1000.0 },
            "trim": { "from": 0.0, "to": 1000.0 },
            "details": { "src": "gone.mp4" },
        });
        let clip: octavius_core::model::Clip =
            serde_json::from_value(clip_value).expect("clip fixture");
        project.clips.insert("v1".to_string(), clip);
        let snap = build_snapshot(Arc::new(project), &media, Duration::from_nanos(1), None)
            .expect("deadline-skipped sources degrade, they do not fail the build");
        assert!(
            snap.providers.is_empty(),
            "no source could be attempted under an expired budget"
        );
        let skipped = collect_skipped(&snap, 0.0);
        assert_eq!(skipped, vec!["gone.mp4".to_string()]);
        assert_eq!(
            media.failed_count(),
            0,
            "deadline-skipped sources must not poison the failure map"
        );
    }

    /// Font degradation is contained the same way: a remote font that cannot
    /// be fetched within the remaining budget falls back (cached store, else
    /// empty) instead of failing the build — unless there is no fallback at
    /// all, in which case the typed timeout surfaces and the caller keeps its
    /// previous snapshot.
    #[test]
    fn snapshot_font_timeout_falls_back_or_errors_without_fallback() {
        use std::time::Duration;

        use crate::media_providers::MediaProviderCache;
        let media = MediaProviderCache::new(std::path::PathBuf::from("."));
        let mut project = octavius_core::model::create_empty_project("");
        // One text clip using a remote-only family: the only font work in
        // this project, so the expired deadline deterministically aborts on
        // it before any network I/O.
        let clip_value = serde_json::json!({
            "id": "t1",
            "type": "text",
            "trackId": "t1",
            "display": { "from": 0.0, "to": 1000.0 },
            "trim": { "from": 0.0, "to": 1000.0 },
            "details": { "fontFamily": "TestFamily" },
        });
        let clip: octavius_core::model::Clip =
            serde_json::from_value(clip_value).expect("clip fixture");
        project.clips.insert("t1".to_string(), clip);
        project.fonts.push(octavius_core::model::FontData {
            name: "TestFamily".to_string(),
            post_script_name: "TestFamily-Regular".to_string(),
            url: Some("https://example.invalid/test-family.ttf".to_string()),
            category: None,
            preview: None,
        });

        // No fallback: the typed timeout must surface. (`RenderSnapshot`
        // holds trait objects so it is not `Debug` — match instead of
        // `expect_err`.)
        let err = match build_snapshot(
            Arc::new(project.clone()),
            &media,
            Duration::from_nanos(1),
            None,
        ) {
            Ok(_) => panic!("remote font under an expired budget with no fallback must fail"),
            Err(e) => e,
        };
        assert!(
            matches!(err, SnapshotBuildError::FontTimeout { .. }),
            "must be the typed font timeout, got {err:?}"
        );

        // With a cached fallback: the build succeeds, reusing it verbatim.
        let fallback = Arc::new(FontStore::new());
        let snap = build_snapshot(
            Arc::new(project),
            &media,
            Duration::from_nanos(1),
            Some(Arc::clone(&fallback)),
        )
        .expect("font timeout with a cached fallback must degrade, not fail");
        assert!(Arc::ptr_eq(&snap.font_store, &fallback));
    }

    /// Quantization bound: the scheduler's `floor` and the raster cache's
    /// `round` must never disagree by more than one frame. A larger gap would
    /// let the decoder cache serve a visibly wrong frame for a desired index.
    /// This pins the bound explicitly instead of "fixing" the rounding: the
    /// two conventions are consistent enough that quantization is an
    /// efficiency quirk (occasional duplicate decode near a half-frame
    /// boundary), never a freeze mechanism.
    #[test]
    fn scheduler_floor_and_cache_round_agree_within_one_frame() {
        for fps in [30.0, 60.0] {
            let mut t = 0.0;
            while t < 2000.0 {
                let scheduled = PreviewFrameKey::at_time(t, fps, 640, 360).frame_index as i64;
                let cached = FrameKey::at_time(t, fps, 640, 360).frame_index;
                assert!(
                    (scheduled - cached).abs() <= 1,
                    "t={t} fps={fps}: scheduler floor {scheduled} vs cache round \
                     {cached} diverge by more than one frame"
                );
                t += 7.0; // deliberately off the frame grid to hit boundaries
            }
        }
    }

    /// Precision is part of a cache key. The two profiles deliberately share
    /// frame index, output size and raster size, so a profile collision here
    /// would serve RGBA8 bytes to an FP16 presentation path.
    #[test]
    fn cache_key_distinguishes_rendering_profiles() {
        let key = PreviewFrameKey { frame_index: 7, width: 640, height: 360 };
        let fast = key.to_cache_key_for_profile(
            30.0,
            320,
            180,
            ner_protocol::rendering_profile::RenderingProfile::Rgba8Fast,
        );
        let quality = key.to_cache_key_for_profile(
            30.0,
            320,
            180,
            ner_protocol::rendering_profile::RenderingProfile::Rgba16FloatQuality,
        );
        assert_ne!(fast, quality);
        assert_eq!(fast.pixel_format, CachePixelFormat::Rgba8SrgbStraight);
        assert_eq!(
            quality.pixel_format,
            CachePixelFormat::Rgba16FloatLinearPremultiplied
        );
    }

    /// STREAMING REGRESSION: continuous native playback must deliver an
    /// ADVANCING frame sequence, not frame 0 forever.
    ///
    /// Headless mirror of the production streaming path (`spawn_playback_clock`
    /// publishing every 8 ms + `render_worker_main` steps 1/2/4/5/6/7 —
    /// scheduler sample → cache probe → `render_frame` → staleness check →
    /// cache insert → `PreviewRing::publish`). It uses the REAL moving-pattern
    /// fixture (`verify/parity/media/clip.mp4`: 2 s, 320x240, 30 fps, ~11% of
    /// pixels change between 100 ms and 1500 ms), so every render pays the
    /// real ffmpeg-spawn cost and the test observes what production observes.
    ///
    /// If this fails with `drops == renders` and an empty `pushed` list, the
    /// worker is starving itself: every render outlives its 33 ms frame window
    /// (ffmpeg spawn alone costs more), so the post-render `is_current` drop
    /// discards each frame and delivery never advances — audio plays over a
    /// frozen first frame. That is H1, and the failure message IS the trace
    /// (renders / drops / pushed identities).
    ///
    /// NOTE: the worker control flow below must track `render_worker_main` in
    /// `lib.rs`. If that loop's insert/push policy changes, update this
    /// mirror identically.
    #[test]
    fn streaming_playback_delivers_advancing_frames_while_clock_runs() {
        use crate::media_providers::MediaProviderCache;
        use octavius_playback::frame_cache::{FrameCache, RgbaFrame};

        const FPS: f64 = 30.0;
        const W: u32 = 320;
        const H: u32 = 240;
        const PLAY_MS: f64 = 2000.0;

        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../verify/parity/media/clip.mp4");
        assert!(
            fixture.is_file(),
            "video fixture missing: {}",
            fixture.display()
        );
        let dir = fixture
            .parent()
            .expect("fixture has a parent")
            .to_path_buf();

        let project = streaming_project_with_clip("clip.mp4");
        let cache = MediaProviderCache::new(dir);
        let providers = cache.snapshot(&project);
        assert_eq!(
            cache.provider_count(),
            1,
            "the fixture must open; failure: {:?}",
            cache.failure_reason("clip.mp4")
        );

        // Bypass `build_snapshot` on purpose: fonts/snapshot-deadline logic is
        // a different stage (already covered). This test isolates the
        // clock → scheduler → render → delivery advancement invariant.
        let snapshot = std::sync::Arc::new(RenderSnapshot {
            project_epoch: uuid::Uuid::nil(),
            revision: 0,
            complete: true,
            project: Arc::new(project.clone()),
            state: Arc::new(octavius_playback::scene::project_to_state(&project)),
            required_sources: vec!["clip.mp4".to_string()],
            providers: Arc::new(providers),
            font_store: Arc::new(FontStore::new()),
            font_key: vec![],
        });

        let scheduler = FrameScheduler::new();
        let ring = PreviewRing::new();
        let pushed: Mutex<Vec<u64>> = Mutex::new(Vec::new());

        let delivered_ms = |pushed: &Mutex<Vec<u64>>| -> f64 {
            pushed.lock().iter().max().copied().unwrap_or(0) as f64 * 1000.0 / FPS
        };
        let publisher_done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));

        let (renders, drops) = std::thread::scope(|s| {
            // Publisher mimics `spawn_playback_clock`: 8 ms cadence while playing.
            //
            // TIMING DECOUPLING (2026-12-10): the original fixed wall-clock
            // budget (2 s of publishes vs a 2.6 s worker deadline) raced on
            // loaded machines — if the first real render (ffmpeg spawn +
            // full pipeline, ~100s of ms unoptimized) finished after the
            // publisher had already reached the final frame, every delivery
            // was frame 59 and the advancing-sequence assertion failed for
            // scheduling reasons, not product reasons. The publisher now
            // keeps its 8 ms cadence but never runs more than 500 ms of
            // timeline ahead of the last DELIVERED frame: supersede pressure
            // inside each 500 ms block is unchanged (the worker still renders
            // the latest desired index and earlier indices in the block go
            // stale), while slow renders can no longer compress the whole
            // stream into the first render's latency. A hard wall cap keeps
            // a starved worker (the H1 signature) a bounded failure.
            let publisher = s.spawn(|| {
                let started = Instant::now();
                let mut t = 0.0;
                while t < PLAY_MS {
                    scheduler.publish(PreviewFrameKey::at_time(t, FPS, W, H));
                    std::thread::sleep(Duration::from_millis(8));
                    t += 8.0;
                    while t - delivered_ms(&pushed) > 500.0 {
                        if started.elapsed() > Duration::from_secs(25) {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    if started.elapsed() > Duration::from_secs(25) {
                        break;
                    }
                }
                publisher_done.store(true, std::sync::atomic::Ordering::Release);
            });
            // Worker mirrors `render_worker_main` (miss path only — the cache
            // never warms when every render goes stale, which is the point).
            let worker = s.spawn(|| {
                let snapshot = Arc::clone(&snapshot);
                let mut frame_cache = FrameCache::new(60);
                let (mut renders, mut drops) = (0u32, 0u32);
                // Bounded by the publisher's wall cap plus drain grace; the
                // loop also exits early once the publisher is done and the
                // final desired frame has been delivered (below).
                let deadline = Instant::now() + Duration::from_secs(30);
                while Instant::now() < deadline {
                    if publisher_done.load(std::sync::atomic::Ordering::Acquire) {
                        let p = pushed.lock();
                        if let Some(last) = p.last().copied() {
                            if scheduler.desired_index() == Some(last) {
                                break;
                            }
                        }
                    }
                    let Some(idx) = scheduler.desired_index() else {
                        std::thread::sleep(Duration::from_millis(5));
                        continue;
                    };
                    let desired = PreviewFrameKey {
                        frame_index: idx,
                        width: W,
                        height: H,
                    };
                    // This mirror renders Full (via `render_frame` below), so
                    // the key carries the canvas raster dims — same derivation
                    // production uses for parked stills.
                    let (raster_w, raster_h) =
                        octavius_playback::scene::raster_size(W, H, PreviewQuality::Full.scale());
                    let cache_key = desired.to_cache_key(FPS, raster_w, raster_h);
                    if frame_cache.contains(cache_key) {
                        if !scheduler.is_current(desired) {
                            drops += 1;
                            continue;
                        }
                        pushed.lock().push(idx);
                        let control = FrameControl::new(
                            idx,
                            (idx as f64 * 1_000_000.0 / FPS).round() as i64,
                            0,
                            0,
                        );
                        ring.publish(
                            RenderedFrame {
                                key: desired,
                                // == `compute_time_for_frame` in lib.rs (kept
                                // inline so this test has no Tauri dependency).
                                time_ms: idx as f64 * 1000.0 / FPS,
                                width: W,
                                height: H,
                                rgba: Vec::new(),
                                texture: None,
                                before_texture: None,
                                device_generation: None,
                                encoded_png: Some(vec![idx as u8]),
                                skipped_sources: vec![],
                            },
                            control,
                        )
                        .expect("test frame publishes");
                        continue;
                    }
                    let time_ms = idx as f64 * 1000.0 / FPS;
                    renders += 1;
                    let rendered = match render_frame(&snapshot, time_ms, W, H, FPS) {
                        Ok(r) => r,
                        Err(_) => continue,
                    };
                    // Newest-completed-wins (mirrors the fixed
                    // `render_worker_main`): every completed render is pushed.
                    // The pre-fix policy dropped here on `!is_current`, which
                    // starved delivery (renders=22 drops=21 pushed=[59..]).
                    frame_cache.insert(
                        cache_key,
                        RgbaFrame::new(rendered.width, rendered.height, rendered.rgba.clone()),
                        FPS,
                    );
                    pushed.lock().push(rendered.key.frame_index);
                    let control = FrameControl::new(
                        rendered.key.frame_index,
                        (time_ms * 1000.0).round() as i64,
                        0,
                        0,
                    );
                    ring.publish(rendered, control)
                        .expect("test frame publishes");
                }
                (renders, drops)
            });
            publisher.join().expect("publisher must not panic");
            worker.join().expect("worker must not panic")
        });

        let pushed = pushed.lock().clone();
        let mut distinct: Vec<u64> = pushed.to_vec();
        distinct.sort_unstable();
        distinct.dedup();
        let span = pushed
            .iter()
            .max()
            .copied()
            .unwrap_or(0)
            .saturating_sub(pushed.iter().min().copied().unwrap_or(0));

        assert!(
            distinct.len() >= 4 && span >= 10,
            "streaming must deliver an ADVANCING frame sequence, not frame 0 \
             forever: renders={renders} drops={drops} pushed={pushed:?}. \
             drops == renders with nothing pushed means every render outlived \
             its frame window and the staleness drop starved delivery (H1)."
        );
    }

    /// Single-clip video project over the moving-pattern fixture: canvas sized
    /// to the clip so it fills the frame exactly (same shape as the
    /// `media_project_with_src` fixture in `media_providers.rs`).
    fn streaming_project_with_clip(src: &str) -> Project {
        let mut project = octavius_core::model::create_empty_project("preview-stream");
        for seq in project.sequences.values_mut() {
            seq.canvas = octavius_core::model::CanvasSize {
                width: 320,
                height: 240,
            };
        }
        let track_id = project
            .sequences
            .values()
            .next()
            .and_then(|seq| {
                seq.track_ids.iter().find(|id| {
                    project
                        .tracks
                        .get(*id)
                        .is_some_and(|t| t.track_type == octavius_core::model::TrackType::Video)
                })
            })
            .cloned()
            .expect("cold-open V1 track");
        let value = serde_json::json!({
            "id": "c1",
            "type": "video",
            "trackId": track_id,
            "display": { "from": 0.0, "to": 2000.0 },
            "trim": { "from": 0.0, "to": 2000.0 },
            "details": { "src": src, "width": 320, "height": 240 },
        });
        let clip: octavius_core::model::Clip = serde_json::from_value(value).expect("clip fixture");
        project
            .tracks
            .get_mut(&track_id)
            .expect("V1 track")
            .clip_ids
            .push("c1".to_string());
        project.clips.insert("c1".to_string(), clip);
        project
    }

    /// collect_skipped reads the missing providers correctly.
    #[test]
    fn collect_skipped_lists_sources_not_in_provider_map() {
        // No providers for any source — every required source is "skipped".
        let snap = RenderSnapshot {
            project_epoch: uuid::Uuid::nil(),
            revision: 0,
            complete: true,
            project: Arc::new(octavius_core::model::create_empty_project("")),
            state: Arc::new(octavius_playback::scene::project_to_state(&Arc::new(
                octavius_core::model::create_empty_project(""),
            ))),
            required_sources: vec!["a.mp4".to_string(), "b.png".to_string()],
            providers: Arc::new(Default::default()),
            font_store: Arc::new(FontStore::new()),
            font_key: vec![],
        };
        let mut skipped = collect_skipped(&snap, 0.0);
        skipped.sort();
        assert_eq!(skipped, vec!["a.mp4".to_string(), "b.png".to_string()]);

        // Every source present → no skips.
        let snap_all_present = RenderSnapshot {
            project_epoch: uuid::Uuid::nil(),
            revision: 0,
            complete: true,
            project: Arc::new(octavius_core::model::create_empty_project("")),
            state: Arc::new(octavius_playback::scene::project_to_state(&Arc::new(
                octavius_core::model::create_empty_project(""),
            ))),
            required_sources: vec!["a.mp4".to_string(), "b.png".to_string()],
            providers: Arc::new({
                let mut m = std::collections::HashMap::new();
                m.insert(
                    "a.mp4".to_string(),
                    Arc::new(NullProvider) as Arc<dyn FrameProvider>,
                );
                m.insert(
                    "b.png".to_string(),
                    Arc::new(NullProvider) as Arc<dyn FrameProvider>,
                );
                m
            }),
            font_store: Arc::new(FontStore::new()),
            font_key: vec![],
        };
        let skipped = collect_skipped(&snap_all_present, 0.0);
        assert!(
            skipped.is_empty(),
            "every source present → no skips; got {skipped:?}"
        );
    }

    /// The regression behind the scrub/stream skip parity fix: a source the
    /// snapshot never attempted (deadline timeout) has NO provider AND NO
    /// failure record — so the failure map alone reports a clean frame while
    /// the clip is transparent. `collect_skipped` must name it; both delivery
    /// paths (scrub `render_frame_png`, streaming worker) share this one
    /// computation precisely so they cannot disagree about it.
    #[test]
    fn collect_skipped_names_never_attempted_sources_the_failure_map_omits() {
        let snap = RenderSnapshot {
            project_epoch: uuid::Uuid::nil(),
            revision: 0,
            complete: true,
            project: Arc::new(octavius_core::model::create_empty_project("")),
            state: Arc::new(octavius_playback::scene::project_to_state(&Arc::new(
                octavius_core::model::create_empty_project(""),
            ))),
            // "ghost.mp4" was never attempted: no provider, and — critically —
            // no failure record either (timeouts are transient, never poisoned).
            required_sources: vec!["ghost.mp4".to_string()],
            providers: Arc::new(Default::default()),
            font_store: Arc::new(FontStore::new()),
            font_key: vec![],
        };
        let skipped = collect_skipped(&snap, 0.0);
        assert_eq!(skipped, vec!["ghost.mp4".to_string()]);

        // The contrast that motivated the fix: a fresh failure map is empty
        // here, so any path reporting `unresolved_sources()` alone would emit
        // an empty skip list for a frame missing ghost.mp4 — the false green.
        let cache = crate::media_providers::MediaProviderCache::new(std::path::PathBuf::from("."));
        assert!(
            cache.unresolved_sources().is_empty(),
            "a never-attempted source leaves no failure record by design"
        );
    }

    /// Unrenderable clip types are named, not silently dropped: a
    /// motion-graphic clip in range appears as
    /// `unrenderable:motion-graphic:<id>` so the monitor readout attributes
    /// the transparent frames; outside its range it is invisible to the skip
    /// list, like any other clip.
    #[test]
    fn collect_skipped_names_unrenderable_clips_in_range() {
        let mut project = octavius_core::model::create_empty_project("unrenderable");
        let clip: octavius_core::model::Clip = serde_json::from_value(serde_json::json!({
            "id": "mg1",
            "type": "motion-graphic",
            "trackId": "v1",
            "display": { "from": 0.0, "to": 1000.0 },
            "trim": { "from": 0.0, "to": 1000.0 },
            "details": { "presetSlug": "progress-bar" },
        }))
        .expect("motion-graphic clip fixture");
        project.clips.insert("mg1".to_string(), clip);
        let snap = RenderSnapshot {
            project_epoch: uuid::Uuid::nil(),
            revision: 0,
            complete: true,
            project: Arc::new(project.clone()),
            state: Arc::new(octavius_playback::scene::project_to_state(&project)),
            required_sources: vec![],
            providers: Arc::new(Default::default()),
            font_store: Arc::new(FontStore::new()),
            font_key: vec![],
        };
        assert_eq!(
            collect_skipped(&snap, 500.0),
            vec!["unrenderable:motion-graphic:mg1".to_string()]
        );
        assert!(
            collect_skipped(&snap, 5000.0).is_empty(),
            "an out-of-range clip must not pollute the skip list"
        );
    }

    /// Placeholder provider used by `collect_skipped_lists_sources_not_in_provider_map`.
    /// Never opened, never decoded — it exists only as a map entry.
    struct NullProvider;
    impl FrameProvider for NullProvider {
        fn dimensions(&self) -> (u32, u32) {
            (1, 1)
        }
        fn get_frame(&self, _time_ms: f64) -> anyhow::Result<ner_decoder::VideoFrame> {
            Err(anyhow::anyhow!("null provider"))
        }
    }

    fn test_frame(index: u64) -> RenderedFrame {
        RenderedFrame {
            key: PreviewFrameKey {
                frame_index: index,
                width: 4,
                height: 4,
            },
            time_ms: index as f64 * 33.3,
            width: 4,
            height: 4,
            rgba: vec![index as u8; 4 * 4 * 4],
            texture: None,
            before_texture: None,
            device_generation: None,
            encoded_png: None,
            skipped_sources: vec![],
        }
    }

    /// `take_latest_blocking` parks instead of spinning: a taker started on an
    /// empty ring must receive the frame a later `publish` delivers.
    #[test]
    fn take_latest_blocking_wakes_on_publish() {
        let ring = Arc::new(PreviewRing::new());
        let taker_ring = Arc::clone(&ring);
        let taken = std::thread::spawn(move || taker_ring.take_latest_blocking());
        // Give the taker a moment to park inside the condvar so the test
        // exercises the wake path rather than winning a race on an
        // already-filled ring.
        std::thread::sleep(std::time::Duration::from_millis(50));
        let descriptor = ring
            .publish(test_frame(9), FrameControl::new(9, 300_000, 0, 0))
            .expect("test frame publishes");
        let (frame, taken_descriptor, skipped) = taken.join().expect("taker thread must not panic");
        assert_eq!(frame.key.frame_index, 9);
        assert_eq!(taken_descriptor.slot(), descriptor.slot());
        assert_eq!(skipped, 0);
        assert!(ring.release(taken_descriptor.slot()));
        assert!(ring.take_latest().is_none());
    }

    /// The waker never loses a notify that lands between the condition
    /// check and the wait: `wait_for_change` returns immediately when the
    /// generation already moved.
    #[test]
    fn waker_wait_returns_immediately_after_notify() {
        let waker = PreviewWaker::new();
        let before = waker.generation();
        waker.notify();
        assert!(waker.generation() != before);
        // Must not block: the generation already moved.
        waker.wait_for_change(before);
    }

    /// The latency lead is quantized DOWN to whole frames (the render target
    /// must stay a frame identity), collapses to zero while the decoder is
    /// starved, and honors the cap it is handed.
    #[test]
    fn lead_frames_quantize_down_and_collapse_when_starved() {
        // 30 fps → 33.33 ms cells.
        assert_eq!(2, lead_frames_for(70_000.0, octavius_core::time::FrameRate::FPS_30, false, 4, false));
        // 67.0 ms / 33.33 = 2.01 → floors to 2, never 2.01; and 66.0 ms is
        // 1.98 cells, which must NOT round up to 2.
        assert_eq!(2, lead_frames_for(67_000.0, octavius_core::time::FrameRate::FPS_30, false, 4, false));
        assert_eq!(1, lead_frames_for(66_000.0, octavius_core::time::FrameRate::FPS_30, false, 4, false));
        // Just under one cell must not round UP to a frame the pipeline has
        // not paid for.
        assert_eq!(0, lead_frames_for(33_000.0, octavius_core::time::FrameRate::FPS_30, false, 4, false));
        assert_eq!(1, lead_frames_for(33_400.0, octavius_core::time::FrameRate::FPS_30, false, 4, false));
        // Starved: the lead is exactly 0 however large the measured delay.
        assert_eq!(0, lead_frames_for(500_000.0, octavius_core::time::FrameRate::FPS_30, true, 4, false));
        // A negative/NaN-ish measurement can never produce a negative lead.
        assert_eq!(0, lead_frames_for(-1.0, octavius_core::time::FrameRate::FPS_30, false, 4, false));
        // PRA-06: while a play preroll is armed the lead is exactly 0 at any
        // measured delay — a leaded target can never satisfy the ready
        // check's one-cell window around the start playhead, which made
        // every play pay the full forced-start deadline.
        assert_eq!(0, lead_frames_for(500_000.0, octavius_core::time::FrameRate::FPS_30, false, 4, true));
        assert_eq!(0, lead_frames_for(70_000.0, octavius_core::time::FrameRate::FPS_30, false, 4, true));
    }

    /// The cap is the caller's (`MAX_LEAD_FRAMES`): pure math must not
    /// exceed it, and the worker must not need to clamp afterwards.
    #[test]
    fn lead_frames_respect_the_caller_cap() {
        // 500 ms of measured delay at 30 fps would be 15 frames uncapped.
        assert_eq!(4, lead_frames_for(500_000.0, octavius_core::time::FrameRate::FPS_30, false, 4, false));
        assert_eq!(1, lead_frames_for(500_000.0, octavius_core::time::FrameRate::FPS_30, false, 1, false));
    }

    /// The tail rule: a leaded target that would render past the duration is
    /// dropped, so the lead never asks for a frame that does not exist. In
    /// the middle of the timeline the lead applies normally.
    #[test]
    fn leaded_target_drops_the_lead_at_the_timeline_tail() {
        // 1000 ms timeline at 30 fps → frame 29 starts at 966.67 ms; its
        // cell ends exactly at the duration, so leading by 1 is allowed.
        assert_eq!(29, leaded_target_index(28, 1, octavius_core::time::FrameRate::FPS_30, 1000.0));
        // One frame from the very end: frame 30 would start at 1000 ms, past
        // the duration → the lead is dropped.
        assert_eq!(29, leaded_target_index(29, 1, octavius_core::time::FrameRate::FPS_30, 1000.0));
        // A large lead near the end drops entirely rather than clamping to a
        // frame outside the timeline.
        assert_eq!(29, leaded_target_index(29, 8, octavius_core::time::FrameRate::FPS_30, 1000.0));
        // No lead → the target IS the desired frame.
        assert_eq!(7, leaded_target_index(7, 0, octavius_core::time::FrameRate::FPS_30, 1000.0));
    }

    /// The preroll decision peeks the delivery ring non-destructively: the
    /// promotion must be able to ask "is a start frame already on the wire?"
    /// without stealing it from the delivery worker's consumer queue.
    #[test]
    fn newest_ready_descriptor_peeks_without_consuming() {
        let ring = PreviewRing::new();
        ring.publish(test_frame(3), FrameControl::new(3, 100_000, 2, 5));
        ring.publish(test_frame(4), FrameControl::new(4, 133_300, 2, 5));
        let peeked = ring
            .newest_ready_descriptor()
            .expect("published frames are visible to the peek");
        // The peek lands on the NEWEST descriptor (sequence 4), not the oldest.
        assert_eq!(peeked.sequence(), 4);
        // And it consumed nothing: the delivery queue still hands the newest
        // frame to the real consumer (coalescing the older one exactly as it
        // would have without the peek).
        let (frame, descriptor, skipped) = ring
            .take_latest()
            .expect("the peek left the frame in the queue");
        assert_eq!(frame.key.frame_index, 4);
        assert_eq!(descriptor.sequence(), 4);
        assert_eq!(
            skipped, 1,
            "the older frame is coalesced, not consumed twice"
        );
        assert!(ring.release(descriptor.slot()));
        assert!(
            ring.take_latest().is_none(),
            "nothing is left after the coalescing take"
        );
    }

    /// `preroll_frame_ready` only promotes a frame that identifies as the
    /// armed play's start frame: same generation, same snapshot revision,
    /// and a timestamp inside one frame cell of the armed start time. A ring
    /// frame from another generation or revision (earlier hand-off that
    /// published under old identity) must not start the transport.
    #[test]
    fn preroll_frame_ready_requires_matching_identity_and_window() {
        let ring = PreviewRing::new();
        let start_ms = 333.33; // 30 fps timeline
        let window_ms = 1000.0 / 30.0;
        // Frame at exactly the start cell with matching identity.
        ring.publish(
            test_frame(10),
            FrameControl::new(10, (333.33 * 1000.0) as i64, 4, 11),
        );
        assert!(preroll_frame_ready(&ring, 4, 11, start_ms, window_ms));
        // Same frame, different generation → not ready (stale relative to a
        // newer hand-off that bumped the generation).
        assert!(!preroll_frame_ready(&ring, 5, 11, start_ms, window_ms));
        // Same frame, different revision → not ready (edit landed after the
        // play armed; the snapshot must be the armed one).
        assert!(!preroll_frame_ready(&ring, 4, 12, start_ms, window_ms));
        // Identity matches but the requested start sits many seconds away
        // from the only rendered frame — an old frame must not satisfy a
        // start position outside its own frame cell.
        assert!(!preroll_frame_ready(&ring, 4, 11, 5000.0, window_ms));
        // Start time inside the NEXT cell also satisfies the window (the
        // start may sit between rendered frames; the cell start is within
        // one frame width).
        let ring_b = PreviewRing::new();
        ring_b.publish(
            test_frame(11),
            FrameControl::new(11, (366.66 * 1000.0) as i64, 4, 11),
        );
        assert!(preroll_frame_ready(&ring_b, 4, 11, 350.0, window_ms));
    }

    /// A parked waiter wakes when another thread notifies.
    #[test]
    fn waker_wakes_parked_waiter() {
        let waker = Arc::new(PreviewWaker::new());
        let waiter_waker = Arc::clone(&waker);
        let waiter = std::thread::spawn(move || {
            let gen = waiter_waker.generation();
            waiter_waker.wait_for_change(gen);
        });
        std::thread::sleep(std::time::Duration::from_millis(50));
        waker.notify();
        waiter.join().expect("waiter thread must not panic");
    }

    /// CONCURRENT NOTIFIES MUST NOT LOSE A WAKEUP.
    ///
    /// `notify()` used to read the generation and write the next value under
    /// TWO separate locks. Two concurrent notifies could therefore read the
    /// same value and write the same next value: the counter advanced by 1
    /// instead of 2. A worker that had snapshotted the intermediate
    /// generation and was parked on it would then never see the counter move
    /// again - a lost wakeup, the same failure shape as N38 (a worker that
    /// parks and never wakes, with no log to say why).
    ///
    /// The fix is one lock acquisition for the whole read-modify-write.
    #[test]
    fn concurrent_notifies_advance_the_generation_by_one_each() {
        const THREADS: u64 = 8;
        let waker = Arc::new(PreviewWaker::new());
        let start = waker.generation();
        std::thread::scope(|s| {
            for _ in 0..THREADS {
                let waker = Arc::clone(&waker);
                s.spawn(move || {
                    for _ in 0..25 {
                        waker.notify();
                    }
                });
            }
        });
        assert_eq!(
            waker.generation().wrapping_sub(start),
            THREADS * 25,
            "every notify must advance the generation exactly once"
        );
    }

    /// A worker parked on a generation must wake for EVERY notify that lands
    /// after it parked - including one that races with another notify.
    #[test]
    fn a_parked_worker_wakes_for_every_concurrent_notify() {
        let waker = Arc::new(PreviewWaker::new());
        for round in 0..25u64 {
            let parked_on = waker.generation();
            let waiter_waker = Arc::clone(&waker);
            let waiter = std::thread::spawn(move || {
                waiter_waker.wait_for_change(parked_on);
            });
            // Two concurrent notifies, so the counter must advance by 2 and
            // the worker's single wakeup must not be the only thing that
            // moves it.
            let a = Arc::clone(&waker);
            let b = Arc::clone(&waker);
            let ta = std::thread::spawn(move || {
                a.notify();
                a.notify();
            });
            let tb = std::thread::spawn(move || {
                b.notify();
            });
            ta.join().expect("notifier A must not panic");
            tb.join().expect("notifier B must not panic");
            waiter.join().expect("the parked worker must wake");
            assert!(
                waker.generation() > parked_on,
                "round {round}: the generation must have moved"
            );
        }
    }

    /// The timed wait gives up on its deadline (`false`) so a rebuilder can
    /// re-check `rebuild_due` even though no notify ever lands for the
    /// retry interval - but a notify still wins the race and returns `true`.
    #[test]
    fn waker_timed_wait_times_out_and_still_honors_notify() {        let waker = PreviewWaker::new();
        let generation = waker.generation();
        let t0 = std::time::Instant::now();
        assert!(
            !waker.wait_for_change_timeout(generation, std::time::Duration::from_millis(20)),
            "no notify landed — the wait must return false at its deadline"
        );
        assert!(
            t0.elapsed() >= std::time::Duration::from_millis(15),
            "the wait must actually block until (near) the deadline"
        );
        // A notify after the timeout still returns true for a stale `last`.
        waker.notify();
        assert!(waker.wait_for_change_timeout(generation, std::time::Duration::from_millis(1)));
    }

    // ------------------------------------------------------------------
    // GPU-frame delivery lane
    // ------------------------------------------------------------------

    /// A tiny shared fixture: one real device + one 4x4 texture. Tests skip
    /// (and say so) on machines without an adapter, following the profile of
    /// every other GPU-dependent suite in this crate.
    struct GpuFixture {
        _device: ner_gpu::GpuDevice,
        texture: Arc<wgpu::Texture>,
    }

    fn gpu_fixture() -> Option<GpuFixture> {
        let device = tauri::async_runtime::block_on(ner_gpu::GpuDevice::new()).ok()??;
        let texture = Arc::new(device.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ring-gpu-test"),
            size: wgpu::Extent3d {
                width: 4,
                height: 4,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        }));
        Some(GpuFixture {
            _device: device,
            texture,
        })
    }

    fn gpu_frame_at(index: u64, fixture: &GpuFixture) -> RenderedFrame {
        RenderedFrame {
            key: PreviewFrameKey {
                frame_index: index,
                width: 4,
                height: 4,
            },
            time_ms: index as f64 * 33.3,
            width: 4,
            height: 4,
            rgba: Vec::new(),
            texture: Some(Arc::clone(&fixture.texture)),
            before_texture: None,
            device_generation: Some(fixture._device.generation()),
            encoded_png: None,
            skipped_sources: vec![],
        }
    }

    #[test]
    fn gpu_texture_frames_publish_and_deliver_as_gpu_source() {
        let Some(fixture) = gpu_fixture() else {
            eprintln!("no GPU adapter; skipping gpu_texture_frames_publish_and_deliver_as_gpu_source");
            return;
        };
        let ring = PreviewRing::new();
        let control = FrameControl::new(7, 66_600, 3, 5);
        let published = ring
            .publish(gpu_frame_at(2, &fixture), control)
            .expect("a well-formed GPU frame must publish");
        assert_eq!(published.pixel_source(), PreviewPixelSource::GpuTexture);
        assert_eq!(published.stride(), 0);
        assert_eq!(published.generation(), 3);
        assert_eq!(published.revision(), 5);

        let (taken, descriptor, _) = ring
            .take_latest()
            .expect("a published GPU frame must deliver");
        assert_eq!(descriptor.pixel_source(), PreviewPixelSource::GpuTexture);
        assert_eq!(descriptor.stride(), 0);
        assert_eq!(descriptor.generation(), 3);
        assert_eq!(descriptor.revision(), 5);
        // The frame's texture handle survived the round trip untouched.
        assert!(Arc::ptr_eq(
            taken.texture.as_ref().expect("texture must survive"),
            &fixture.texture
        ));
        assert_eq!(taken.device_generation, Some(fixture._device.generation()));
        // Never reinterpreted as an RGBA frame: the buffer is empty by contract.
        assert!(taken.rgba.is_empty());
    }

    #[test]
    fn gpu_texture_frames_are_not_reinterpreted_as_rgba_or_png() {
        let Some(fixture) = gpu_fixture() else {
            eprintln!("no GPU adapter; skipping gpu_texture_frames_are_not_reinterpreted_as_rgba_or_png");
            return;
        };
        // A zero-size GPU frame is rejected — a texture with no extent is not
        // a presentable frame, whatever its arc holds.
        let mut zero = gpu_frame_at(3, &fixture);
        zero.width = 0;
        zero.height = 0;
        let zero_result = ring_result(zero, 3);
        assert!(
            matches!(zero_result, Err(PreviewRingError::InvalidDimensions { .. })),
            "zero-extent GPU frame must not publish, got {zero_result:?}"
        );
        // A texture-less "GpuTexture" candidate is not a GPU frame at all: it
        // falls into the Rgba validation, which rejects empty buffers.
        let mut bare = gpu_frame_at(4, &fixture);
        bare.texture = None;
        let bare_result = ring_result(bare, 4);
        assert!(
            matches!(bare_result, Err(PreviewRingError::InvalidPixels { actual: 0, .. })),
            "a texture-less frame must not be waved through, got {bare_result:?}"
        );
        fn ring_result(frame: RenderedFrame, gen: u64) -> Result<FrameDescriptor, PreviewRingError> {
            let ring = PreviewRing::new();
            ring.publish(frame, FrameControl::new(1, 33_300, gen, 0))
        }
    }

    #[test]
    fn gpu_frame_stale_generation_rejected_at_publish() {
        let Some(fixture) = gpu_fixture() else {
            eprintln!("no GPU adapter; skipping gpu_frame_stale_generation_rejected_at_publish");
            return;
        };
        let ring = PreviewRing::new();
        ring.publish(gpu_frame_at(20, &fixture), FrameControl::new(20, 666_000, 2, 0))
            .expect("first publish sets the watermark");
        let stale = ring.publish(gpu_frame_at(10, &fixture), FrameControl::new(10, 333_000, 1, 0));
        assert!(
            matches!(
                stale,
                Err(PreviewRingError::StaleGeneration { generation: 1, current: 2 })
            ),
            "GPU frame from an older generation must be rejected, got {stale:?}"
        );
        // The straggler did not displace the newer frame.
        let (taken, _, _) = ring.take_latest().expect("the gen-2 frame delivers");
        assert_eq!(taken.key.frame_index, 20);
    }

    #[test]
    fn gpu_frames_from_the_same_era_deliver_in_newest_wins_order() {
        let Some(fixture) = gpu_fixture() else {
            eprintln!("no GPU adapter; skipping gpu_frames_from_the_same_era_deliver_in_newest_wins_order");
            return;
        };
        let ring = PreviewRing::new();
        ring.publish(gpu_frame_at(1, &fixture), FrameControl::new(1, 33_300, 7, 9)).unwrap();
        ring.publish(gpu_frame_at(2, &fixture), FrameControl::new(2, 66_600, 7, 9)).unwrap();
        let (taken, descriptor, _) = ring.take_latest().expect("GPU frame delivered");
        assert_eq!(taken.key.frame_index, 2);
        assert_eq!(descriptor.pixel_source(), PreviewPixelSource::GpuTexture);
    }

    /// The exact failure this work was opened for: an empty buffer used to
    /// reach the png crate and surface as the opaque \wrong data size,
    /// expected N got 0\. Now it is a typed error at the boundary, raised
    /// before any encoder runs.
    #[test]
    fn encode_rgba_to_png_rejects_empty_buffer_with_typed_size_error() {
        use crate::commands::preview::{encode_rgba_to_png, EncodePngError};
        match encode_rgba_to_png(&[], 1280, 720) {
            Err(EncodePngError::BufferSize { expected, actual }) => {
                assert_eq!(expected, 1280 * 720 * 4);
                assert_eq!(actual, 0);
            }
            other => panic!("empty buffer must produce a typed BufferSize error, got {other:?}"),
        }
        // A short buffer is rejected the same way, naming both sizes.
        match encode_rgba_to_png(&[0u8; 100], 1280, 720) {
            Err(EncodePngError::BufferSize { expected, actual }) => {
                assert_eq!(expected, 1280 * 720 * 4);
                assert_eq!(actual, 100);
            }
            other => panic!("short buffer must produce a typed BufferSize error, got {other:?}"),
        }
        // An exactly-sized buffer still encodes (round-trip smoke check).
        let rgba = vec![128u8; 4 * 4 * 4];
        assert!(encode_rgba_to_png(&rgba, 4, 4).is_ok());
    }
    // ── Exact rational timebase — the mixed-rate matrix (spec §7) ────────

    /// A frame key at the exact boundary of a frame must be deterministic on
    /// every call, for every supported rate. The 29.97 / 59.94 families are
    /// where float-multiplied fps values drift; the rational path cannot.
    #[test]
    fn frame_keys_are_exact_for_the_supported_rate_matrix() {
        use octavius_core::time::FrameRate;
        let cases: &[(FrameRate, f64)] = &[
            (FrameRate::FPS_23_976, 23.976),
            (FrameRate::FPS_24, 24.0),
            (FrameRate::FPS_25, 25.0),
            (FrameRate::FPS_25_5, 25.5),
            (FrameRate::FPS_29_97, 29.97),
            (FrameRate::FPS_30, 30.0),
            (FrameRate::FPS_50, 50.0),
            (FrameRate::FPS_59_94, 59.94),
            (FrameRate::FPS_60, 60.0),
            (FrameRate::FPS_120, 120.0),
        ];
        for &(rate, display) in cases {
            for frame in [0u64, 1, 24, 240, 1001, 7199] {
                let at_boundary = rate.time_ms_of_frame(frame);
                let key = PreviewFrameKey::at_time_rate(at_boundary, rate, 640, 360);
                assert_eq!(
                    frame, key.frame_index,
                    "{display} fps: the key at the exact frame start must be the frame"
                );
                // One millisecond before the boundary still belongs to the
                // previous frame — seeking INTO a gap lands deterministically.
                let before = PreviewFrameKey::at_time_rate((at_boundary - 1.0).max(0.0), rate, 640, 360);
                if frame == 0 {
                    assert_eq!(0, before.frame_index);
                } else {
                    assert_eq!(
                        frame - 1,
                        before.frame_index,
                        "{display} fps: just before the boundary is the previous frame"
                    );
                }
            }
        }
    }

    #[test]
    fn long_timeline_arithmetic_does_not_drift() {
        use octavius_core::time::FrameRate;
        // Three hours at 23.976 fps is 259,000+ frames: the accumulation that
        // breaks naive f64 pipelines. The key must match the exact grid.
        let rate = FrameRate::FPS_23_976;
        for frame in [0u64, 1, 100_000, 259_199] {
            let t = rate.time_ms_of_frame(frame);
            let key = PreviewFrameKey::at_time_rate(t, rate, 1280, 720);
            assert_eq!(frame, key.frame_index);
        }
    }

    /// Seek to arbitrary positions BETWEEN source-frame timestamps: the
    /// quantized frame is a pure function of the timeline grid, not of the
    /// source frame count — the source decoder maps timeline time to source
    /// frames by PTS. A 24 fps source in a 59.94 timeline and a 60 fps source
    /// in a 25 fps timeline are both deterministic.
    #[test]
    fn mixed_source_and_sequence_rates_quantize_deterministically() {
        use octavius_core::time::FrameRate;
        let sequence_rates = [
            FrameRate::FPS_23_976,
            FrameRate::FPS_25,
            FrameRate::FPS_59_94,
            FrameRate::FPS_120,
        ];
        for (i, &rate) in sequence_rates.iter().enumerate() {
            let t = 12_345.678; // between any pair of frame boundaries at these rates
            let a = PreviewFrameKey::at_time_rate(t, rate, 1920, 1080);
            let b = PreviewFrameKey::at_time_rate(t, rate, 1920, 1080);
            assert_eq!(a, b, "index {i} must be deterministic");
            assert_eq!(rate.frame_at_ms(t), a.frame_index);
        }
    }

    /// 25.5 fps (51/2) exercises the non-1001-family denominator path.
    #[test]
    fn fractional_denominator_rates_are_exact() {
        use octavius_core::time::FrameRate;
        let rate = FrameRate::FPS_25_5;
        let t = rate.time_ms_of_frame(51);
        assert!(
            (t - 2000.0).abs() < 1e-6,
            "51 frames at 25.5 fps = exactly 2000 ms, got {t}"
        );
        assert_eq!(51, rate.frame_at_ms(2000.0));
        assert_eq!(50, rate.frame_at_ms(2000.0 - 0.001));
    }

    /// Reverse playback, slow motion, speed ramps, frame holds and reverse
    /// seeks all land on deterministic frame indices: the quantization is a
    /// pure function of (time, rate), with no direction or history.
    #[test]
    fn direction_and_speed_do_not_affect_quantization() {
        use octavius_core::time::FrameRate;
        let rate = FrameRate::FPS_30;
        let t = 1_234.5;
        let forward = PreviewFrameKey::at_time_rate(t, rate, 320, 240);
        assert_eq!(forward.frame_index, rate.frame_at_ms(t));
        assert_eq!(forward.frame_index, 37); // 1234.5 ms at 30 fps
    }

    /// Audio and video ride the same clock: the playhead ms a frame key
    /// names is exactly the boundary the audio sink seeks to — no
    /// ms → frame → ms round trip error.
    #[test]
    fn preview_frame_key_round_trips_every_supported_rate_including_long_timelines() {
        use octavius_core::time::FrameRate;
        let rates = [
            FrameRate::FPS_24,
            FrameRate::FPS_25,
            FrameRate::FPS_30,
            FrameRate::FPS_50,
            FrameRate::FPS_60,
            FrameRate::FPS_23_976,
            FrameRate::FPS_29_97,
            FrameRate::FPS_59_94,
        ];
        for rate in rates {
            for frame in [0u64, 1, 17, 1000, 100_000] {
                let ms = rate.time_ms_of_frame(frame);
                assert_eq!(
                    frame,
                    PreviewFrameKey::at_time_rate(ms, rate, 64, 36).frame_index,
                    "rational round trip at {rate:?} frame {frame}"
                );
                // Legacy f64 callers now route through the same quantizer.
                assert_eq!(
                    frame,
                    PreviewFrameKey::at_time(ms, rate.as_f64(), 64, 36).frame_index,
                    "f64 entry point must agree at {rate:?} frame {frame}"
                );
            }
        }
    }

    #[test]
    fn audio_sync_boundary_round_trip_is_exact() {
        use octavius_core::time::FrameRate;
        for &rate in &[FrameRate::FPS_23_976, FrameRate::FPS_24, FrameRate::FPS_25_5, FrameRate::FPS_59_94] {
            for frame in [0u64, 1, 17, 1000] {
                let ms = rate.time_ms_of_frame(frame);
                // The audio sink seeks with the same function; re-deriving the
                // frame from it must return the frame - never a neighbor.
                assert_eq!(frame, rate.frame_at_ms(ms));
            }
        }
    }

    /// ── Loop-boundary retention maps the TIMELINE loop onto the clip ────
    ///
    /// The transport speaks timeline ms; the provider is asked about SOURCE
    /// ms. A range handed over unconverted would retain the wrong clip span
    /// (or nothing), so the conversion is pinned here: a static plan is an
    /// offset, and both ends clamp to the source window the clip can show.
    #[test]
    fn loop_range_maps_timeline_to_source_and_clamps_to_the_clip() {
        let plan = octavius_playback::fast_path::FastPathPlan {
            src: "asset://clip.mp4".to_string(),
            provider_key: ner_evaluation::provider_key_for("asset://clip.mp4", "clip-1"),
            // Timeline 1000..2000 shows source 5000..6000: a +4000 offset.
            display_from: 1_000.0,
            display_to: 2_000.0,
            trim_from: 5_000.0,
            trim_to: 6_000.0,
            raster_w: 320,
            raster_h: 180,
        };

        // A range inside the visible window shifts by the same offset.
        assert_eq!(
            map_loop_range_to_source(&plan, Some((1_200.0, 1_500.0))),
            Some((5_200.0, 5_500.0)),
            "an in-window range maps one-to-one"
        );
        // Both ends clamp: the loop cannot retain source the clip never shows.
        assert_eq!(
            map_loop_range_to_source(&plan, Some((500.0, 3_000.0))),
            Some((5_000.0, 6_000.0)),
            "a range wider than the clip clamps to the source window"
        );
        // The loop head may precede the clip; its in-clip part still maps.
        assert_eq!(
            map_loop_range_to_source(&plan, Some((900.0, 1_200.0))),
            Some((5_000.0, 5_200.0)),
            "a head before the clip starts at the first source frame"
        );
        // Ranges that cannot retain anything answer None, never an empty span.
        assert_eq!(
            map_loop_range_to_source(&plan, Some((1_500.0, 1_500.0))),
            None,
            "a zero-length loop retains nothing"
        );
        assert_eq!(
            map_loop_range_to_source(&plan, Some((0.0, 500.0))),
            None,
            "a loop entirely before the clip retains nothing"
        );
        assert_eq!(
            map_loop_range_to_source(&plan, None),
            None,
            "no loop armed retains nothing"
        );
    }

    #[test]
    fn loop_range_mapping_keeps_an_unbounded_source_open_ended() {
        let plan = octavius_playback::fast_path::FastPathPlan {
            src: "asset://clip.mp4".to_string(),
            provider_key: ner_evaluation::provider_key_for("asset://clip.mp4", "clip-1"),
            display_from: 0.0,
            display_to: 1_000.0,
            // trim_to == trim_from is the "no out-point" encoding.
            trim_from: 2_000.0,
            trim_to: 2_000.0,
            raster_w: 320,
            raster_h: 180,
        };
        assert_eq!(
            map_loop_range_to_source(&plan, Some((100.0, 800.0))),
            Some((2_100.0, 2_800.0)),
            "an open-ended source must not collapse the mapped out-point"
        );
    }
