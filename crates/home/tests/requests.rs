use home_model::{assistant::*, *};
use std::collections::BTreeMap;

const TABLES: [&str; 3] = [
    include_str!("../../../assets/locales/fr.tsv"),
    include_str!("../../../assets/locales/de.tsv"),
    include_str!("../../../assets/locales/es.tsv"),
];

fn ask(p: &Project, request: &str) -> Vec<Command> {
    suggest(p, 0, request, 0, None).unwrap_or_else(|e| panic!("{request} · {e}"))
}

fn same(p: &Project, english: &str, variants: &[&str]) {
    let expected = ask(p, english);
    for v in variants {
        assert_eq!(
            serde_json::to_value(ask(p, v)).unwrap(),
            serde_json::to_value(&expected).unwrap(),
            "{v} vs {english}"
        );
    }
}

#[test]
fn every_example_matches_the_english_proposal() {
    let p = Project::example();
    for table in TABLES {
        let terms = table
            .lines()
            .filter_map(|s| s.split_once('\t'))
            .collect::<BTreeMap<_, _>>();
        for &origin in EXAMPLES {
            same(&p, origin, &[terms[origin]]);
        }
    }
}

#[test]
fn localized_edits_keep_numbers_scope_counts_and_colour() {
    let p = Project::example();
    same(
        &p,
        "Move the sofa 0.1 m east and paint the sofa blue",
        &[
            "Déplace le canapé de 0,1 m vers l’est et peins le canapé en bleu",
            "Verschiebe das Sofa 0,1 Meter nach Osten und färbe das Sofa blau",
            "Mueve el sofá 0,1 metros al este y pinta el sofá de azul",
        ],
    );
    same(
        &p,
        "Apply industrial style to the bedroom",
        &[
            "Applique le style industriel dans la chambre",
            "Wende den industriellen Stil im Schlafzimmer an",
            "Aplica el estilo industrial al dormitorio",
        ],
    );
    same(
        &p,
        "Move the kitchen against the north wall and add an island",
        &[
            "Déplace la cuisine contre le mur nord et ajoute un îlot",
            "Verschiebe die Küche an die Nordwand und füge eine Insel hinzu",
            "Mueve la cocina contra la pared norte y añade una isla",
        ],
    );
    same(
        &Project::prototype(),
        "Add a wardrobe 210 x 60 x 220 cm with three compartments, four shelves and 2 drawers in the bedroom",
        &[
            "Ajoute une armoire de 210 × 60 × 220 cm avec trois compartiments, quatre étagères et 2 tiroirs dans la chambre",
            "Füge einen Kleiderschrank 210 x 60 x 220 cm mit drei Fächern, vier Einlegeböden und 2 Schubladen ins Schlafzimmer ein",
            "Añade un armario de 210 x 60 x 220 cm con tres compartimentos, cuatro estantes y 2 cajones al dormitorio",
        ],
    );
    same(
        &p,
        "Resize the sofa 200 x 90 x 80 cm",
        &[
            "Redimensionne le canape à 200 × 90 × 80 cm",
            "Skaliere das Sofa auf 200x90x80 cm",
            "Cambia el tamaño del sofá a 200 x 90 x 80 cm",
        ],
    );
}

#[test]
fn reject_negative_edits_in_every_language() {
    let p = Project::example();
    for request in [
        "don't delete the sofa",
        "ne supprime pas le canapé",
        "N'ajoute jamais de plante",
        "Sofa nicht löschen",
        "Keine Pflanze ins Schlafzimmer stellen",
        "No borres el sofá",
        "No elimina el sofá",
        "Nunca añade una planta",
        "Pas de changement",
        "remove nothing",
    ] {
        assert!(suggest(&p, 0, request, 0, None).is_err(), "{request}");
    }
}

#[test]
fn room_names_and_commands_may_use_different_languages() {
    let mut p = Project::example();
    let r = p.levels[0]
        .rooms
        .iter_mut()
        .find(|r| r.name == "Bedroom")
        .unwrap();
    let room = r.id;
    r.name = "Schlafzimmer".into();
    for t in [
        "Ajoute une plante dans la chambre",
        "Anade una planta al dormitorio",
        "Pflanze ins Schlafzimmer stellen",
        "Add a plant to the bedroom",
    ] {
        let Command::Place { at, .. } = ask(&p, t)[0] else {
            panic!()
        };
        assert!(inside(at, &p.levels[0].room(room).unwrap().points), "{t}");
    }
}

#[test]
fn painting_a_missing_or_ambiguous_room_never_repaints_the_whole_floor() {
    let mut p = Project::example();
    let sofa = p.levels[0]
        .items
        .iter()
        .find(|i| i.kind == "sofa")
        .unwrap()
        .id;
    let Command::Move { id, delta } = ask(&p, &format!("Déplace #{sofa} de 10 cm vers l’est"))[0]
    else {
        panic!()
    };
    assert_eq!((id, delta), (sofa, pt(100., 0.)));
    same(
        &p,
        "Paint the bedroom walls blue",
        &[
            "Peins les murs de la chambre en bleu",
            "Streiche die Wände im Schlafzimmer blau",
            "Pinta las paredes del dormitorio de azul",
        ],
    );
    for text in [
        "Paint the guest room walls white",
        "Peins les murs du garage en bleu",
        "Streiche die Wände im Keller weiß",
        "Pinta las paredes del patio de blanco",
    ] {
        assert!(suggest(&p, 0, text, 0, Some(sofa)).is_err(), "{text}");
    }
    p.levels[0].rooms[0].name = "Chambre".into();
    p.levels[0].rooms[1].name = "Bedroom".into();
    assert!(suggest(&p, 0, "Peins les murs de la chambre en bleu", 0, None).is_err());
    assert_eq!(
        suggest(&p, 0, "Paint all walls sage", 0, Some(sofa))
            .unwrap()
            .len(),
        p.levels[0].walls.len()
    );
}

#[test]
fn compound_placement_keeps_counts_colours_dimensions_and_references() {
    let p = Project::prototype();
    let request =
        "Add two blue plants and a lamp to the bedroom. Rotate it 20 degrees, then paint it red.";
    let commands = ask(&p, request);
    let next = p.preview(0, &commands).unwrap();
    let level = &next.levels[0];
    let room = level.rooms.iter().find(|r| r.name == "Bedroom").unwrap();
    let placed = level
        .items
        .iter()
        .filter(|i| i.id >= p.next_id)
        .collect::<Vec<_>>();
    assert_eq!(placed.len(), 3);
    for piece in &placed {
        assert!(room.contains(piece.pos), "{piece:?}");
    }
    assert_eq!(placed[0].kind, "plant");
    assert_eq!(placed[1].kind, "plant");
    assert_eq!(placed[2].kind, "lamp");
    assert_ne!(placed[0].pos, placed[1].pos);
    assert!(matches!(commands.last(),Some(Command::Paint{id,..}) if *id==placed[2].id));
    assert!(
        matches!(&commands[commands.len()-2],Command::Rotate{id,degrees} if *id==placed[2].id && *degrees==20.)
    );
    assert_eq!(
        commands
            .iter()
            .filter(|op| matches!(op,Command::Paint{color,..} if color[2]>color[0]))
            .count(),
        2
    );
    assert!(warnings(&p, &next, 0).is_empty());
    let request = "Add a blue sofa 170 x 82 x 88 cm to the bedroom";
    let next = p.preview(0, &ask(&p, request)).unwrap();
    let i = next.levels[0].item(p.next_id).unwrap();
    assert_eq!([i.width, i.depth, i.height], [1700., 820., 880.]);
    same(
        &p,
        "Add two blue plants to the bedroom",
        &[
            "Ajoute deux plantes bleues dans la chambre",
            "Füge zwei blaue Pflanzen im Schlafzimmer hinzu",
            "Añade dos plantas azules en el dormitorio",
        ],
    );
}

#[test]
fn a_plural_subject_cannot_redirect_a_follow_up_to_the_selection() {
    let p = Project::example();
    for request in [
        "Add two plants to the bedroom and rotate it",
        "Add 25 plants",
        "Add 0 lamps",
        "Add a plant. Delete it. Paint it blue.",
    ] {
        assert!(suggest(&p, 0, request, 0, Some(23)).is_err(), "{request}");
    }
}
