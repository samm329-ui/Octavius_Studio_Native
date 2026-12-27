// Check public native time-grid utilities against integer reference arithmetic.
use octavius_core::time_convert::{
    audio_source_at, source_at, PositiveRational, PrerollPolicy,
    RationalTime, SourceFrameMap,
};
use octavius_core::temporal::FrameIndex;

fn nearest_even(n: i128, d: i128) -> i64 {
    let q = n.div_euclid(d);
    let r = n.rem_euclid(d);
    (q + i128::from(2*r > d || (2*r == d && q % 2 != 0))) as i64
}

fn main() {
    let mut checks = 0;
    for (num, den) in [(24,1), (24000,1001), (30000,1001), (60000,1001), (25,1)] {
        let rate = PositiveRational::new(num, den).unwrap();
        let map = SourceFrameMap::Cfr { fps: rate };
        for n in (0..10000).chain([24_000, 108_000, 1_000_000]) {
            let t = RationalTime::from_frames(n, rate).unwrap();
            assert_eq!(map.frame_at(t).unwrap().index, n as u64);
            if n > 0 { assert_eq!(map.last_frame_before(t).unwrap().index, n as u64 - 1); }
            for sample_rate in [44_100, 48_000] {
                let expected = nearest_even(i128::from(n) * 1000 * i128::from(den) * i128::from(sample_rate), i128::from(num) * 1000);
                let got = audio_source_at(0, i64::MAX, sample_rate, PositiveRational::new(1,1).unwrap(), t, false).unwrap();
                assert_eq!(got, expected);
                checks += 1;
            }
            checks += 1;
        }
    }
    let rate = PositiveRational::new(24,1).unwrap();
    let map = SourceFrameMap::Vfr {
        pts: [0,30,70,110].into_iter().map(RationalTime::from_ms_int).collect(),
        default_duration: RationalTime::from_ms_int(40),
    };
    assert_eq!(map.frame_at(RationalTime::from_ms_int(70)).unwrap().index, 2);
    assert_eq!(map.last_frame_before(RationalTime::from_ms_int(70)).unwrap().index, 1);
    let first_reverse = source_at(FrameIndex(0), rate, FrameIndex(0), RationalTime::from_ms_int(0),
        RationalTime::from_ms_int(110), PositiveRational::new(1,1).unwrap(), true, &map, PrerollPolicy::Reject).unwrap();
    assert_eq!(first_reverse, RationalTime::from_ms_int(70));
    println!("{checks} CFR and audio-grid checks passed, plus VFR boundary and reverse checks.");
}
