use cpal::traits::{DeviceTrait, HostTrait};

fn main() {
    let host = cpal::default_host();
    println!("host={:?}", host.id());
    match host.default_output_device() {
        Some(d) => println!("default_output={:?}", d.name()),
        None => println!("default_output=none"),
    }
    match host.output_devices() {
        Ok(devices) => for d in devices {
            println!("device={:?} default_config={:?}", d.name(), d.default_output_config());
            match d.supported_output_configs() {
                Ok(configs) => for c in configs {
                    println!("  channels={} rate={}..{} format={:?} buffer={:?}",
                        c.channels(), c.min_sample_rate().0, c.max_sample_rate().0,
                        c.sample_format(), c.buffer_size());
                },
                Err(e) => println!("  config_error={e}"),
            }
        },
        Err(e) => println!("enumeration_error={e}"),
    }
}
