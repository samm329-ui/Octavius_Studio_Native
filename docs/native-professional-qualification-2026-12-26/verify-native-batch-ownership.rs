// Demonstrate legacy batch behavior using two independent gesture owners.
use octavius_app::dispatch::Store;
use octavius_core::commands::{set_project_name, update_track_solo};

fn main() {
    let mut store = Store::new("original");
    let track = store.project.tracks.values().find(|t| t.name == "V1").unwrap().id.clone();
    assert!(!store.project.tracks[&track].solo);
    // A opens and changes the project name. B independently opens and solos a track.
    store.begin_batch();
    assert!(store.dispatch(set_project_name("gesture A")));
    store.begin_batch();
    assert!(store.dispatch(update_track_solo(&track, true)));
    // A cancels before B closes. The stack restores B's checkpoint.
    store.cancel_batch(true);
    store.end_batch();
    println!("After A cancels and B ends: name={}, solo={}", store.project.name, store.project.tracks[&track].solo);
    assert_eq!(store.project.name, "gesture A");
    assert!(!store.project.tracks[&track].solo);
    println!("Independent ownership would preserve B's solo and restore the original name.");
}
