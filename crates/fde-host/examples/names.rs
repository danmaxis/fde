//! Run with `cargo run -p fde-host --example names` for a deterministic sampler.
use fde_host::naming::{NameGenerator, NameKind, NameRequest, NameSubject, NativeName};
use fde_types::{OrganizationId, PersonId};

fn main() {
    let generator = NameGenerator::built_in().expect("valid bundled naming packs");
    for (id, pack) in &generator.config().packs {
        println!("\n{id}:");
        for number in 1..=5 {
            let subject = match pack.kind {
                NameKind::Character => NameSubject::Character(PersonId(number)),
                NameKind::Faction => NameSubject::Faction(OrganizationId(number)),
            };
            let request = NameRequest {
                world_seed: 42011,
                namespace: "naming-demo/epoch-1".into(),
                subject,
                pack: Some(id.clone()),
                native: None,
            };
            let name = generator.resolve(&request).expect("valid sample request");
            println!("  {number}: {}", name.display);
        }
    }
    let request = NameRequest {
        world_seed: 42011,
        namespace: "naming-demo/epoch-1".into(),
        subject: NameSubject::Character(PersonId(100)),
        pack: None,
        native: Some(NativeName {
            display: "李小龍".into(),
            source: "example-game".into(),
            reference: "actor:100".into(),
        }),
    };
    println!(
        "\nImported unchanged: {}",
        generator.resolve(&request).unwrap().display
    );
}
