//! Device-loss boundary tests: [`SharedGpuDevice::retire_if_lost`] removes
//! ONLY a lost device, and [`RenderPipeline::gpu_device_lost`] tracks the
//! device flag through the pipeline. These tests need a real wgpu device to
//! put in the slot; on machines without an adapter they print SKIP and pass.

use super::*;

/// Full retirement chain on a real device: empty slot is a no-op, a healthy
/// device is never retired, a marked-lost device is retired exactly once and
/// leaves the slot empty (so a later warm/recovery rebuild can publish a
/// replacement — publication is set-if-empty, retirement must make room).
#[test]
fn retire_if_lost_removes_only_a_lost_device() {
    let pipeline = RenderPipeline::with_backend_blocking(64, 36, None);
    let Some(device) = pipeline.gpu_device() else {
        eprintln!("SKIP retire_if_lost_removes_only_a_lost_device: no GPU adapter available");
        return;
    };
    let shared = SharedGpuDevice::default();

    // Empty slot: nothing to retire, never an error.
    assert!(!shared.retire_if_lost());
    assert!(!shared.is_warm());

    // Healthy published device: retirement must not touch it.
    assert!(shared.publish(device.clone()));
    assert!(!shared.retire_if_lost());
    assert!(shared.is_warm());

    // Lost device: retired, slot empty, and a second call is a no-op.
    device.mark_lost();
    assert!(shared.retire_if_lost());
    assert!(!shared.is_warm());
    assert!(!shared.retire_if_lost());
}

/// The pipeline-side loss view: `gpu_device_lost` reads the SAME flag every
/// holder's clone shares, flipping only when the device reports lost.
#[test]
fn gpu_device_lost_tracks_the_device_flag() {
    let pipeline = RenderPipeline::with_backend_blocking(64, 36, None);
    let Some(device) = pipeline.gpu_device() else {
        eprintln!("SKIP gpu_device_lost_tracks_the_device_flag: no GPU adapter available");
        return;
    };
    assert!(!pipeline.gpu_device_lost());
    device.mark_lost();
    assert!(pipeline.gpu_device_lost());
}

#[test]
fn lost_device_can_be_replaced_and_render_again() {
    use crate::pipeline::Backend;
    let frame = EvaluatedFrame {
        global_grading: Default::default(), time_ms: 0.0, frame_index: 0,
        clips: vec![], background_color: Some([200, 100, 50, 255]),
    };
    let mut first = RenderPipeline::with_backend_blocking(8, 8, None);
    let Some(device) = first.gpu_device() else {
        eprintln!("SKIP no GPU adapter for device replacement");
        return;
    };
    let shared = SharedGpuDevice::default();
    assert!(shared.publish(device.clone()));
    let before = first.render_frame(&frame, &Default::default()).unwrap().rgba;
    let generation = device.generation();
    device.mark_lost();
    assert!(shared.retire_if_lost());
    let mut cpu = RenderPipeline::with_backend_blocking(8, 8, Some(Backend::Cpu));
    let fallback = cpu.render_frame(&frame, &Default::default()).unwrap().rgba;
    let mut replacement = RenderPipeline::with_backend_blocking(8, 8, None);
    let new_device = replacement.gpu_device().expect("replacement GPU device");
    assert_ne!(generation, new_device.generation());
    assert!(shared.publish(new_device));
    let after = replacement.render_frame(&frame, &Default::default()).unwrap().rgba;
    assert_eq!(before.len(), fallback.len());
    assert_eq!(before, after);
    assert!(fallback.iter().zip(&after).all(|(a, b)| a.abs_diff(*b) <= 2));
}
