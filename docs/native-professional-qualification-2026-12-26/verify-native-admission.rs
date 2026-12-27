// Isolated process. Simulates accounted bytes without allocating large buffers.
use ner_protocol::resource_pressure::{
    add_subsystem_bytes, aggregate_memory_snapshot, request_memory_admission,
    set_memory_ceilings, set_subsystem_bytes, try_reserve_foreground,
    AdmissionOutcome, AdmissionPriority, SubsystemMemory,
};
use std::sync::{Arc, Barrier};

fn main() {
    const MIB: u64 = 1024 * 1024;
    set_memory_ceilings(700 * MIB, 768 * MIB);
    set_subsystem_bytes(SubsystemMemory::FrameCache, 700 * MIB);
    let gate = Arc::new(Barrier::new(2));
    let workers: Vec<_> = (0..2).map(|_| {
        let gate = Arc::clone(&gate);
        std::thread::spawn(move || {
            let result = request_memory_admission("audit", 60 * MIB, AdmissionPriority::NonEssential);
            gate.wait();
            if matches!(result, AdmissionOutcome::Admitted) {
                add_subsystem_bytes(SubsystemMemory::FrameCache, 60 * MIB);
            }
            matches!(result, AdmissionOutcome::Admitted)
        })
    }).collect();
    let admitted = workers.into_iter().map(|w| w.join().unwrap()).filter(|v| *v).count();
    let total = aggregate_memory_snapshot().total_bytes;
    println!("Advisory admissions: {admitted}; accounted total: {} MiB", total / MIB);
    assert_eq!(admitted, 2);
    assert_eq!(total, 820 * MIB);
    set_subsystem_bytes(SubsystemMemory::FrameCache, 700 * MIB);
    let first = try_reserve_foreground(60 * MIB).expect("first reservation");
    assert!(try_reserve_foreground(60 * MIB).is_none());
    drop(first);
    assert!(try_reserve_foreground(60 * MIB).is_some());
    println!("Reservation rejects the second request and releases on drop.");
}
