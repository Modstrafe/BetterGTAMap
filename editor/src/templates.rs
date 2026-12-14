//! Starting sets for "New from template…", built only from library models.
//! The workshop yard and the pool lounge are the two places that already
//! exist in the game.

use crate::library::Library;
use crate::model::{Premises, Prop};

pub struct Template {
    pub name: &'static str,
    pub about: &'static str,
    pub build: fn(&Library) -> Premises,
}

pub const TEMPLATES: [Template; 3] = [
    Template {
        name: "Workshop yard",
        about: "Eleven workshop props in three rows, as placed in the game at Bayside.",
        build: workshop_yard,
    },
    Template {
        name: "Pool lounge",
        about: "Sofa, coffee table, lamp, speaker, cooler, parasol and a lounger.",
        build: pool_lounge,
    },
    Template {
        name: "Empty",
        about: "No props; position taken from the player when the game is running.",
        build: empty,
    },
];

fn prop(lib: &Library, short: &str, offset: [f64; 3]) -> Prop {
    let model = format!("prop_am_{short}");
    let label = lib.find(&model).map(|p| p.label.clone()).unwrap_or_default();
    Prop::new(&model, &label, offset)
}

fn workshop_yard(lib: &Library) -> Premises {
    let rows: [(&str, [f64; 3]); 11] = [
        ("shelf_tyres_01a", [-1.5, 6.5, -1.0]),
        ("workbench_metal_01a", [0.7, 6.5, -1.1]),
        ("tool_drawer_01a", [2.7, 6.5, -1.2]),
        ("compressor_01a", [-1.5, 4.8, -1.0]),
        ("worklight_01a", [0.6, 4.8, -1.1]),
        ("tool_topchest_01a", [2.7, 4.8, -1.2]),
        ("car_jack_01a", [-1.3, 3.1, -1.0]),
        ("engine_hoist_01a", [0.8, 3.1, -1.1]),
        ("barrel_metal_01a", [2.7, 3.1, -1.2]),
        ("roadcone_01a", [-1.8, 1.1, -1.0]),
        ("roadcone_01a", [3.0, 1.1, -1.2]),
    ];
    Premises {
        id: "prop.workshop_yard".into(),
        name: "Workshop Yard".into(),
        kind: "workshop".into(),
        price: 4500,
        description: "A paved yard fitted out as a workshop.".into(),
        position: [-461.0, 1223.5, 3.1],
        props: rows.iter().map(|(m, o)| prop(lib, m, *o)).collect(),
        ..Default::default()
    }
}

fn pool_lounge(lib: &Library) -> Premises {
    let rows: [(&str, [f64; 3]); 7] = [
        ("speaker_01a", [3.2, 1.6, -1.0]),
        ("light_floor_lamp_01a", [3.4, 2.6, -1.0]),
        ("sofa_01a_3s", [3.0, 4.0, -1.0]),
        ("table_coffee_01a", [1.8, 4.0, -1.0]),
        ("ice_cooler_01a", [1.9, 5.8, -1.0]),
        ("parasol_01a", [3.2, 6.0, -1.0]),
        ("lounger_01a", [1.8, 7.6, -1.0]),
    ];
    Premises {
        id: "prop.pool_lounge".into(),
        name: "Pool Lounge".into(),
        kind: "lounge".into(),
        price: 3000,
        description: "A shaded corner by the pool with a sofa and a lounger.".into(),
        position: [-460.2, 1239.0, 3.7],
        props: rows.iter().map(|(m, o)| prop(lib, m, *o)).collect(),
        ..Default::default()
    }
}

fn empty(_lib: &Library) -> Premises {
    Premises {
        id: "prop.new_place".into(),
        name: "New place".into(),
        kind: "house".into(),
        price: 1000,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_use_only_library_models() {
        let (lib, _) = Library::load(None);
        for t in TEMPLATES.iter() {
            let p = (t.build)(&lib);
            for pr in &p.props {
                let l = lib.find(&pr.model).unwrap_or_else(|| panic!("{} not in library", pr.model));
                assert!(l.tried);
                assert!(!pr.label.is_empty());
            }
        }
        assert_eq!((TEMPLATES[0].build)(&lib).props.len(), 11);
        assert_eq!((TEMPLATES[1].build)(&lib).props.len(), 7);
    }
}
