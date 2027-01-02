use craft_media::interleave::{InterleaveError, Interleaver};

#[test]
fn releases_packets_in_timestamp_order_after_streams_end() {
    let mut interleaver = Interleaver::new(2, 100);
    interleaver.push(0, 20, "video").expect("video");
    interleaver.push(1, 10, "audio").expect("audio");
    interleaver.end_all();
    assert_eq!(interleaver.pop().expect("pop").expect("packet").value, "audio");
    assert_eq!(interleaver.pop().expect("pop").expect("packet").value, "video");
    assert!(interleaver.pop().expect("pop").is_none());
}

#[test]
fn rejects_packets_older_than_the_previous_stream_timestamp() {
    let mut interleaver = Interleaver::new(1, 100);
    interleaver.push(0, 20, ()).expect("first");
    assert!(matches!(interleaver.push(0, 19, ()), Err(InterleaveError::OutOfOrder { .. })));
}
