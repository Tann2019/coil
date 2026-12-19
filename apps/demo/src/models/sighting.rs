use coil::prelude::*;

coil::model! {
    #[table = "sightings"]
    pub struct Sighting {
        pub id: i64,
        pub user_id: Option<i64>,
        pub spotted_by: String,
        pub species: String,
        pub place: String,
        pub seen_on: String,
        pub note: String,
    }
}

pub struct Species {
    pub key: &'static str,
    pub name: &'static str,
    pub is_venomous: bool,
}

pub const SPECIES: &[Species] = &[
    Species { key: "coral", name: "Coral snake", is_venomous: true },
    Species { key: "diamondback", name: "Western diamondback", is_venomous: true },
    Species { key: "timber", name: "Timber rattlesnake", is_venomous: true },
    Species { key: "garter", name: "Garter snake", is_venomous: false },
    Species { key: "green", name: "Smooth green snake", is_venomous: false },
    Species { key: "kingsnake", name: "Scarlet kingsnake", is_venomous: false },
];

fn find_species(key: &str) -> Option<&'static Species> {
    for it in SPECIES {
        if it.key == key {
            return Some(it);
        }
    }
    None
}

const SHORT_NOTE: usize = 140;

impl Sighting {
    pub fn species_name(&self) -> &'static str {
        match find_species(&self.species) {
            Some(it) => it.name,
            None => "Unknown snake",
        }
    }

    pub fn is_venomous(&self) -> bool {
        match find_species(&self.species) {
            Some(it) => it.is_venomous,
            None => false,
        }
    }

    pub fn short_note(&self) -> String {
        let mut short = String::new();
        let mut count = 0;
        for c in self.note.chars() {
            if count == SHORT_NOTE {
                short.push('…');
                return short;
            }
            short.push(c);
            count += 1;
        }
        short
    }
}
