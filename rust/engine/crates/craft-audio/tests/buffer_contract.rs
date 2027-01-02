use craft_audio::AudioBuffer;

#[test]
fn interleaved_stereo_preserves_channel_order_and_drops_partial_frame() {
    let buffer = AudioBuffer::from_interleaved(48_000, 2, &[0.25, -0.5, 0.75, -1.0, 0.1]);
    assert_eq!(buffer.frames(), 2);
    assert_eq!(buffer.channels, vec![vec![0.25, 0.75], vec![-0.5, -1.0]]);
    assert_eq!(buffer.interleaved(), vec![0.25, -0.5, 0.75, -1.0]);
}

#[test]
fn zero_channels_produces_an_empty_buffer() {
    let buffer = AudioBuffer::from_interleaved(48_000, 0, &[1.0]);
    assert_eq!(buffer.frames(), 0);
    assert!(buffer.channels.is_empty());
}
