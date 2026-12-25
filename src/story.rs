//! The story: the world's cities lost their ink, and every plumling that gets home brings some back.
//! Colour soaks into the city behind a level, and the local tune comes back voice by voice.

use crate::lang::{say, tr};
use crate::audio::{PlaySfx, Sfx};
use crate::festival::FESTIVALS;
use crate::game::{Game, Kit, Play};
use crate::look::{city_of, Backdrop, CITIES};
use crate::settings::{path, read_json, write_json, Progress};
use crate::ui::{Overlay, Screen, UiState};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use plumlings_core::{CLASSIC, EVENTS, PER_WORLD};

pub struct StoryPlugin;

impl Plugin for StoryPlugin {
    fn build(&self, app: &mut App) {
        let mut seen: Seen = read_json(&path("story.json")).unwrap_or_default();
        for list in [&mut seen.arrived, &mut seen.feasts, &mut seen.whole] {
            list.retain(|c| *c < CITIES.len());
            list.sort_unstable();
            list.dedup();
        }
        app.insert_resource(Story { seen, ..default() })
            .add_systems(Update, (soak, tell).after(Play));
    }
}

/// Which parts of the story were told.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq)]
#[serde(default)]
struct Seen {
    intro: bool,
    arrived: Vec<usize>,
    feasts: Vec<usize>,
    whole: Vec<usize>,
    end: bool,
}

#[derive(Resource, Default)]
pub struct Story {
    /// How much colour the city on screen shows, 0..1.
    pub colour: f32,
    city: Option<usize>,
    seen: Seen,
    told: bool,
}

impl Story {
    /// How loud a layer of the city's music is.
    pub fn voice(&self, layer: usize) -> f32 {
        let ramp = |a: f32, b: f32| ((self.colour - a) / (b - a)).clamp(0.0, 1.0);
        match layer {
            0 => 1.0,
            1 => ramp(0.02, 0.18),
            _ => ramp(0.45, 0.80),
        }
    }
}

/// How much one level gives its city. A landmark counts double.
fn share(city: usize, index: usize) -> f32 {
    let n = (0..CLASSIC).filter(|i| city_of(city / 3, *i) == city).count() as f32 + 2.0;
    if index >= CLASSIC { 2.0 / n } else { 1.0 / n }
}

/// How much colour a city has back, 0..1.
pub fn restored(p: &Progress, city: usize) -> f32 {
    (0..PER_WORLD).filter(|i| city_of(city / 3, *i) == city && p.done[city / 3][*i]).map(|i| share(city, i)).sum::<f32>().min(1.0)
}

fn soak(mut story: ResMut<Story>, game: Res<Game>, kit: Option<Res<Kit>>, progress: Res<Progress>, time: Res<Time>, mut mattes: ResMut<Assets<Backdrop>>) {
    let Some(kit) = kit else { return };
    let mut goal = restored(&progress, game.city);
    if game.world == EVENTS {
        // On its big day a city wears all its colours.
        goal = 1.0;
    } else if game.demo {
        goal = goal.max(0.6);
    } else if !progress.done[game.world][game.index] {
        // Every rescue shows at once.
        goal += share(game.city, game.index) * (game.sim.saved as f32 / game.sim.level.need.max(1) as f32).min(1.0);
    }
    if story.city.replace(game.city) != Some(game.city) {
        story.colour = goal;
    }
    let step = time.delta_secs() * 0.12;
    story.colour += (goal - story.colour).clamp(-step * 4.0, step);
    let c = story.colour;
    if mattes.get(&kit.mattes).is_some_and(|m| (m.look.y - c).abs() > 0.001) {
        if let Some(m) = mattes.get_mut(&kit.mattes) {
            m.look.y = c;
        }
    }
}

const INTRO: [(&str, &str); 3] = [
    ("Once, the world was drawn in ink.", "Every city had its colours and its song. Then, one winter night, the ink ran dry. Paris went grey. Tokyo fell silent."),
    ("Only the plumlings kept their colour.", "They set out with one bottle of living ink. Whatever you draw with it becomes real, and each plumling that gets home carries a drop back into the city."),
    ("Bring the colour home.", "Take care of them. They have names, and friends who will miss them."),
];

#[rustfmt::skip]
const LAST: (&str, &str) = ("The last drop.", "Nine cities, nine songs, and not a grey street left between them. The bottle is empty. The plumlings do not mind: there is a gate, it is glowing, and nobody has looked behind it yet.");

#[rustfmt::skip]
const ARRIVE: [&str; 9] = [
    "The Seine is a pencil line. Somewhere under the grey, an accordion is trying to remember a waltz.",
    "Big Ben has stopped between two ticks. The fog has eaten everything else.",
    "The Eternal City has not faded in two thousand years. Until now.",
    "The harbour houses used to be red, yellow and blue. Now even the snow looks brighter.",
    "The neon is out. Only the trains still run on time.",
    "The palace roofs have gone pale. An old song waits on the mountain.",
    "The ferries drift on a paper sea. Up on the tower, the wind still blows west to east.",
    "The skyline is an empty sketch. One great pearl still shines.",
    "The lanterns are out around the lake. The turtle has been waiting for you.",
];

#[rustfmt::skip]
const WHOLE: [&str; 9] = [
    "The tower turns bronze from the feet up, and the whole quay begins to waltz.",
    "The bells strike the quarter. Red buses roll out of the fog as if nothing had happened.",
    "Terracotta, gold and pine green. Somebody opens a window and sings.",
    "Red, yellow, blue, one house at a time, all along the harbour.",
    "Pink runs down the streets like rain, and the signs flicker on.",
    "The roofs are green and red again. The song comes down from the mountain.",
    "The domes catch the evening, and the water turns to copper.",
    "Every window lights up at once. The river carries the colours out to sea.",
    "One by one the lanterns float out over the lake. The turtle dives, satisfied.",
];

/// Every fixed text of the story, for the check that all of it is translated.
#[cfg(test)]
pub fn pages() -> Vec<&'static str> {
    INTRO.iter().chain([&LAST]).flat_map(|p| [p.0, p.1]).chain(ARRIVE).chain(WHOLE).collect()
}

/// Queues the pages that are due.
fn tell(mut story: ResMut<Story>, game: Res<Game>, progress: Res<Progress>, mut ui: ResMut<UiState>, mut sfx: EventWriter<PlaySfx>) {
    let mut pages: Vec<(String, String)> = Vec::new();
    let page = |a: &'static str, b: &'static str| (tr(a).to_string(), tr(b).to_string());
    if ui.screen == Screen::Worlds && !story.seen.intro {
        story.seen.intro = true;
        pages.extend(INTRO.iter().map(|p| page(p.0, p.1)));
    }
    let city = game.city;
    let feast = game.world == EVENTS;
    let told = if feast { &story.seen.feasts } else { &story.seen.arrived }.contains(&city);
    if ui.screen == Screen::Play && !game.demo && !told && ui.overlay == Overlay::None && !game.autoplaying() {
        if feast {
            story.seen.feasts.push(city);
            pages.push(page(FESTIVALS[city].name, FESTIVALS[city].story));
        } else {
            story.seen.arrived.push(city);
            pages.push(page(CITIES[city].name, ARRIVE[city]));
        }
    }
    // A finished level: once per result.
    let won = game.recorded && !game.demo && game.sim.success();
    if won && !story.told {
        sfx.write(PlaySfx(Sfx::Bloom));
        if !feast && restored(&progress, city) > 0.99 && !story.seen.whole.contains(&city) && !game.autoplaying() {
            story.seen.whole.push(city);
            pages.push((say("{0} is whole again.", &[&tr(CITIES[city].name)]), tr(WHOLE[city]).into()));
            if story.seen.whole.len() == CITIES.len() && !story.seen.end {
                story.seen.end = true;
                pages.push(page(LAST.0, LAST.1));
            }
        }
    }
    story.told = won;
    if !pages.is_empty() {
        write_json(&path("story.json"), &story.seen);
        ui.after = ui.overlay;
        ui.pages.extend(pages);
        ui.overlay = Overlay::Story;
        ui.dirty = true;
    }
}
