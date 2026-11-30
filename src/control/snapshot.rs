//! **The `Scene`** — what a picture is computed from, numbered (#201, `ADR-0006`).
//!
//! A viewer on another machine draws the same wall from this: the workspaces, the panes in them, where each is
//! looking, what each is hiding, which surface is open, and where the cursors are. `State::scene()` takes one and
//! `State::apply_scene()` builds a wall from it — both in `src/ui/scene.rs`, because the state's fields are the `ui`
//! module's business and this file is only the shape that travels.
//!
//! **What is deliberately not here**, and why: the frame a map thread last drew, the threads themselves, decoded
//! pictures, textures, layout results. Those are the *drawing machine's*, and a viewer makes its own. They are
//! `Pane::frame`, `Pane::map`, `State::pictures`, `State::assets` and the image cache — none of which can be sent,
//! and none of which a picture can be computed from without the machine that drew it.
//!
//! **The water is here too** (#203, #211): the fleet and its fixes, and the four things a pane draws that are
//! **read through** rather than held in the fleet — a hull's card, the newsroom's rows, the facilities, the tactical
//! objects and the structures. A viewer reads nothing from Minos: what the authority read, the scene carries.
//!
//! **Absence is not zero** (`INV-01`): a pane no one named has `name: null`, a pane looking at nothing has
//! `selected: null`, a workspace whose tiling could not be read has `tiling: null` and the wall falls back to a row.
//! A `0` or an empty string would be a claim the wall does not make.
//!
//! **One vocabulary, two readers.** `Seq` is the whole reason a client never replays: a scene is a value, not a
//! stream, so a viewer that has fallen behind takes a fresh one. `v` is the protocol version a client refuses by name
//! (`unsupported protocol version`, `INV-07`).

use serde::{Deserialize, Serialize};

use crate::config::layout::SavedNode;
use crate::control::projection::CameraView;
use crate::data::types::{
    FeedActor, Installation, InstallationType, NewsStory, NewsStoryDetail, Pagination,
    TacticalObjectFacets, TacticalObjectManifestEntry, TacticalObjectPlacement, TniCommandPost,
    UnitCommander, UnitDetail, UnitOrganisation, UnitOrganisationDetail, UnitSpecification,
};
use crate::verb::ViewId;

/// The version a client must speak. A viewer that cannot speak it says so instead of guessing at fields.
pub const SCENE_VERSION: u32 = 1;

/// **The wall, as a picture is computed from it.**
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    /// The protocol version — [`SCENE_VERSION`].
    pub v: u32,
    /// A counter that only goes up, so two scenes can be ordered and a gap is detectable. The authority owns it (#202).
    pub seq: u64,
    /// Which workspace is on screen, as an index into [`Scene::workspace`].
    pub active: usize,
    /// The pane with the keys. `null` on a workspace that holds none — legal since #141.
    pub focused: Option<ViewId>,
    /// The pane drawn over the wall (#85), or `null`.
    pub maximised: Option<ViewId>,
    /// The surfaces a hand can leave open. One at a time, by construction (`ADR-0004`).
    pub surface: Surface,
    /// Every cursor the wall draws (#167, #205), in no meaningful order.
    pub cursors: Vec<CursorAt>,
    /// **The water** (#203): the fleet as the authority holds it. `None` for a scene from a wall that has not read
    /// Minos yet, which is `INV-09`'s "not asked" and not "no hulls".
    #[serde(default)]
    pub water: Option<Water>,
    /// **The facility layer** (#109, #211), or `null` when the authority has read none — which is `INV-09`'s "not
    /// asked", not an empty map. Present in a scene only when it changed (#211), so a viewer keeps what it holds.
    #[serde(default)]
    pub facilities: Option<Facilities>,
    /// **The tactical objects** (#110, #211), or `null`. Same rule as [`Scene::facilities`].
    #[serde(default)]
    pub objects: Option<Objects>,
    /// **The standing orders of battle** (#116, #211), or `null`. Same rule.
    #[serde(default)]
    pub structures: Option<Structures>,
    /// The workspaces, in chip order.
    pub workspace: Vec<Workspace>,
}

/// **The facilities a pane draws** (#109, #211): the layer and the vocabulary behind its counts.
///
/// `age_seconds` is **the authority's** age at the instant this scene was cast — the same rule as a fix's
/// (`INV-06`): a viewer adds only the time since it received the scene, on its own monotonic clock, so five screens
/// agree about how old this read is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Facilities {
    pub age_seconds: f64,
    pub installations: Vec<Installation>,
    /// The type names and the filter's rows. Unpaginated and complete, so a type's count is the cache's (#112).
    pub types: Vec<InstallationType>,
}

/// **The tactical objects** (#110, #211): the operational marks, the offline library, and the picker's vocabulary.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Objects {
    pub age_seconds: f64,
    /// The manifest, keyed by symbol `code` — a page of it would be an incomplete cache, so it travels whole.
    pub manifest: Vec<TacticalObjectManifestEntry>,
    pub placements: Vec<TacticalObjectPlacement>,
    /// The panel's domain and category rows, or `null` when the authority has read no vocabulary (#111).
    pub facets: Option<TacticalObjectFacets>,
}

/// **The standing orders of battle** (#116, #211): the structures, the forests read so far, and the supreme command.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Structures {
    pub age_seconds: f64,
    pub organisations: Vec<UnitOrganisation>,
    /// The trees the authority has read. A structure absent from this list is one no pane asked for, which draws as
    /// the structure's own root rather than as an empty tree.
    pub trees: Vec<UnitOrganisationDetail>,
    /// `GET /tni-commander`, or `null` when it has not been read. A **vacant** post is a `TniCommandPost` whose
    /// commander is absent, which is a different claim from no read at all.
    pub tni: Option<TniCommandPost>,
}

/// **The water** (#203): the fleet, with the ages **the authority measured**.
///
/// A viewer computes nothing it was not told. `age_seconds` is the age at the instant this scene was made, and the
/// viewer adds only the time since it *received* it, on its own monotonic clock — so five screens show one age, and a
/// kiosk whose wall clock is wrong cannot show a different one (`INV-02`, `INV-06`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Water {
    /// Every hull the authority knows, in the order it lists them — including hulls that have never reported, which
    /// is `INV-02`'s "in the picture and not on the map".
    #[serde(default)]
    pub units: Vec<Hull>,
}

/// One hull, as the water carries it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hull {
    pub id_unit: i64,
    pub name: String,
    /// `null` for a hull the source lists without one — an absent hull number is not an empty string.
    pub hull_number: Option<String>,
    /// The newest fix, or `null` for a hull in the picture that has never reported.
    pub position: Option<Pos>,
    /// The fix before it: display interpolation only, never a second truth (`INV-05`).
    pub previous: Option<Pos>,
    /// **The authority's age, in seconds**, at the moment this scene was cast.
    pub age_seconds: f64,
    /// The age the server itself reported with the fix (#335), before this process added any
    /// elapsed time. A prediction is a function of this stamp and `received_at` alone, so a viewer
    /// that rebuilds the picture from a scene draws the same ghost as the wall that cast it.
    /// Defaulted so a scene recorded before #335 still parses.
    #[serde(default)]
    pub reported_age_seconds: f64,
    /// `true` for a fix reconstructed from an offline backlog: history, whatever its age (`INV-03`).
    pub backfilled: bool,
    /// **A person entered this fix**, on the vessel commander's behalf (#288). A device fix is `false`; the field
    /// is defaulted so a scene recorded before the provenance existed still parses.
    #[serde(default)]
    pub manual: bool,
    /// The operator who asserted it, when `manual`.
    #[serde(default)]
    pub reported_by: Option<FeedActor>,
    /// The commander whose report it claims to be, when `manual`.
    #[serde(default)]
    pub reported_for: Option<FeedActor>,
    pub course_deg: Option<f64>,
    pub accuracy_m: Option<f64>,
    pub speed_kn: Option<f64>,
    /// When the server accepted the fix, as the authority read it. Displayed; never arithmetic against a local clock.
    pub received_at: String,
}

/// A point on the water, in degrees.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pos {
    pub lat: f64,
    pub lon: f64,
}

/// One workspace: its name, its tiling, and its panes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Workspace {
    pub name: String,
    /// The pane this workspace would focus, as an index into [`Workspace::pane`]; `null` when it holds none.
    pub focused: Option<u32>,
    /// The tiling, in the **same shape `layout.toml` uses** (#153) — so a scene and the file cannot disagree about
    /// what a split is, and a tiling the wall cannot read falls back to a row in one place.
    pub tiling: Option<SavedNode>,
    pub pane: Vec<Pane>,
}

/// One pane: what it is, where it looks, what it hides, and what it is showing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pane {
    pub id: ViewId,
    pub content: Content,
    /// A camera, for every kind of pane: a tree or newsroom pane keeps one too, because a pane that changes content
    /// and changes back should come back where it was (`layout.toml` says the same).
    #[serde(flatten)]
    pub camera: CameraView,
    /// The operator's name, or `null` for "nobody named this pane" (#83).
    pub name: Option<String>,
    /// The hull this pane's camera is following (#169), or `null`. A follow is a live mode, and a viewer is told
    /// about it because it is what the pane is doing — not because it should be saved.
    pub follow: Option<i64>,
    /// **The facility whose card this pane shows** (#109, #211), or `null` — a facility card is "this pane's card"
    /// too, so a scene that carried only the hull's selection would draw a wall with the right marker layers and one
    /// card missing.
    #[serde(default)]
    pub installation: Option<i64>,
    /// The hull whose card this pane shows (#99), or `null`. The card's *text* is water (#203); the selection is
    /// arrangement, and it is what decides which card is drawn.
    pub selected: Option<i64>,
    pub filter: Filter,
    /// The tree pane's own camera (#127), or `null` on a pane that draws no tree.
    pub tree: Option<Tree>,
    /// The newsroom's tab, page, open story **and the rows** (#136, #211), or `null` on a pane that is not the
    /// newsroom.
    pub news: Option<News>,
    /// **The card's read half** (#99, #211), or `null` when the pane shows no card. The fleet half travels in
    /// [`Water`]; this is what the authority asked Minos for and a viewer must not ask again.
    #[serde(default)]
    pub card: Option<CardAt>,
}

/// **One card's reads** (#211), for the hull in [`Pane::selected`].
///
/// Three `Fetch`es on the wall, three [`Read`]s on the wire: what the wall asked, and what came back. `Failed`
/// travels with its reason because a card that says "unavailable" and a card that is still waiting are different
/// pictures, and the reason is the server's words, not the wall's.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CardAt {
    /// The hull these reads are about, so a scene cannot attach yesterday's commander to today's selection.
    pub unit: i64,
    #[serde(default)]
    pub identity: Read<UnitDetail>,
    #[serde(default)]
    pub commander: Read<Vec<UnitCommander>>,
    #[serde(default)]
    pub specification: Read<Vec<UnitSpecification>>,
}

/// **A read, as a picture draws it** (#211): asked and waiting, answered, or refused with the reason.
///
/// The tags are words because a client must be able to say which of the three it is looking at without inferring it
/// from a `null` — `INV-01`: absence is not zero, and "not answered" is not "answered with nothing".
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "read", rename_all = "lowercase")]
pub enum Read<T> {
    #[default]
    Pending,
    Ready {
        value: T,
    },
    Failed {
        why: String,
    },
}

/// **What a pane is** (#116, #136) — the same three kinds the projection names, with the one field a tree pane needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Content {
    Map,
    Tree {
        /// The structure this pane is about. Absent is **every structure the wall knows** (#116), which is a
        /// different claim from "structure 0".
        #[serde(default)]
        organisation: Option<i64>,
    },
    Newsroom,
}

/// A pane's filter (#111) — what it draws and what it hides.
///
/// The sets are sorted vectors rather than sets: JSON has one shape for a list, the order makes two scenes with the
/// same content compare equal, and a client that rebuilds a set gets the same set.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Filter {
    pub hulls: bool,
    pub installations: bool,
    pub objects: bool,
    #[serde(default)]
    pub hidden_types: Vec<i64>,
    #[serde(default)]
    pub hidden_domains: Vec<i64>,
    #[serde(default)]
    pub hidden_categories: Vec<i64>,
}

/// A tree pane's camera (#127).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tree {
    pub pan_x: f32,
    pub pan_y: f32,
    pub zoom: f32,
    /// Whether a hand has taken the camera — until it has, a resize re-fits (#127).
    pub touched: bool,
}

/// The newsroom pane's view (#136): which tab, which page, and the story it has open.
///
/// The rows are water (#203): a viewer is told what a pane is *showing*, and a story's text arrives with the water
/// because it is what the wall read, not where it is looking.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct News {
    /// The tab, in the word the wire and `layout.toml` both use (`international`, `domestic`, …).
    pub scope: String,
    pub page: u32,
    /// The story whose detail is open, or `null` on the list.
    pub selected: Option<i64>,
    /// **The rows on screen** (#211), with the pager and the open story's articles. A viewer draws the page the
    /// authority read instead of saying "reading the feed…" for a read it cannot make.
    #[serde(default)]
    pub stories: Vec<NewsStory>,
    #[serde(default)]
    pub pagination: Option<Pagination>,
    /// The open story's articles, or `null` on the list. A story that is *being* read and one that *failed* are both
    /// on the way to a picture, so this is a [`Read`] and not an `Option` of the answer (#211): `null` here is "no
    /// story open".
    #[serde(default)]
    pub detail: Option<Read<NewsStoryDetail>>,
    /// `reading`, `ready`, or `failed` — the three states of the read, in the words a client can act on.
    #[serde(default)]
    pub state: String,
    /// How long before this scene was cast the authority read the page, in seconds (`INV-06`).
    #[serde(default)]
    pub age_seconds: f64,
}

/// **The surfaces a hand can leave open** (`ADR-0004`), without the ones a hand *holds*.
///
/// A lift and a border drag are the pointer's, last for milliseconds, and are deliberately outside the door
/// (`ADR-0005`): a viewer's own gesture is its own, and a scene that carried one would be a scene that could strand a
/// pane in the air on somebody else's screen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "open", rename_all = "lowercase")]
pub enum Surface {
    #[default]
    Idle,
    Menu {
        pane: ViewId,
        at: (f32, f32),
        /// Which row's waterfall is open (#140), by its key; `null` for the first surface only.
        row: Option<String>,
        /// The row the keyboard is on (#164), or `null` when no row has the ring.
        ring: Option<usize>,
    },
    /// **A workspace chip's menu** (#242), anchored at a point in window points.
    Workspacemenu {
        index: usize,
        at: (f32, f32),
    },
    Filtering {
        pane: ViewId,
    },
    Renaming {
        target: Target,
        /// What is in the field. The caret goes with it, because a sheet's caret is drawn.
        text: String,
        caret: usize,
    },
    Settings,
}

/// What a rename sheet is naming (#83, #139, #154).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "what", rename_all = "lowercase")]
pub enum Target {
    Pane { pane: ViewId },
    Workspace { index: usize },
}

/// One cursor (#167), as a scene carries it.
///
/// There is one today and a list already, because #205 makes it one per origin: a pointer is a hand, and a fleet has
/// more than one. `moved_at` is on the **frame clock**, so a fade is a function of the picture and not of a wall.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CursorAt {
    /// **Whose pointer** (#205): the wall's own, or a client's name. A scene carries every cursor the wall draws, so a
    /// viewer shows a remote's press where it lands.
    #[serde(default = "wall_origin")]
    pub origin: String,
    pub at: (f32, f32),
    pub down: bool,
    pub moved_at: f64,
}

/// The origin a scene's cursor has when it does not say: the wall's own pointer.
fn wall_origin() -> String {
    "wall".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **A scene survives a round trip through JSON**, which is what a viewer does with it — and the shape is the
    /// one the document names, so a field that arrives as something else is caught here rather than on a phone.
    #[test]
    fn a_scene_round_trips_through_its_own_json() {
        let scene = Scene {
            v: SCENE_VERSION,
            seq: 7,
            active: 0,
            focused: Some(2),
            maximised: None,
            surface: Surface::Menu {
                pane: 2,
                at: (10.0, 20.0),
                row: None,
                ring: Some(3),
            },
            cursors: vec![CursorAt {
                origin: "ctl".to_string(),
                at: (1.0, 2.0),
                down: false,
                moved_at: 0.5,
            }],
            water: Some(Water {
                units: vec![Hull {
                    id_unit: 1,
                    name: "MV Straits".to_string(),
                    hull_number: Some("IMO 1".to_string()),
                    position: Some(Pos {
                        lat: -6.1,
                        lon: 106.8,
                    }),
                    previous: None,
                    age_seconds: 12.5,
                    reported_age_seconds: 12.5,
                    backfilled: false,
                    manual: false,
                    reported_by: None,
                    reported_for: None,
                    course_deg: Some(90.0),
                    accuracy_m: Some(8.0),
                    speed_kn: Some(4.0),
                    received_at: "2026-11-14T08:00:00Z".to_string(),
                }],
            }),
            // **The read half** (#211): a card's three reads and the three caches, so the round trip covers the fields
            // a viewer draws that the wall's fleet does not carry.
            facilities: Some(Facilities {
                age_seconds: 30.0,
                installations: Vec::new(),
                types: Vec::new(),
            }),
            objects: None,
            structures: Some(Structures {
                age_seconds: 4.0,
                organisations: Vec::new(),
                trees: Vec::new(),
                tni: None,
            }),
            workspace: vec![Workspace {
                name: "Straits watch".to_string(),
                focused: Some(0),
                tiling: None,
                pane: vec![Pane {
                    id: 2,
                    content: Content::Tree {
                        organisation: Some(4),
                    },
                    camera: CameraView {
                        lat: -6.1,
                        lon: 106.8,
                        zoom: 9.0,
                    },
                    name: Some("Chain".to_string()),
                    follow: Some(12),
                    selected: None,
                    filter: Filter {
                        hulls: true,
                        ..Filter::default()
                    },
                    tree: Some(Tree {
                        pan_x: 1.0,
                        pan_y: 2.0,
                        zoom: 1.5,
                        touched: true,
                    }),
                    news: None,
                    installation: None,
                    card: Some(CardAt {
                        unit: 12,
                        identity: Read::Pending,
                        commander: Read::Failed {
                            why: "the commander read was refused".to_string(),
                        },
                        specification: Read::Ready { value: Vec::new() },
                    }),
                }],
            }],
        };
        let text = serde_json::to_string(&scene).expect("a scene serialises");
        let back: Scene = serde_json::from_str(&text).expect("and parses");
        assert_eq!(back, scene, "the round trip is the identity: {text}");
    }

    /// **A content kind a client does not know is a refusal, not a default** (`INV-07`): the enum is tagged, so a
    /// fourth kind fails to parse instead of arriving as a map pane.
    #[test]
    fn an_unknown_kind_of_pane_is_not_a_map_pane() {
        let json = r#"{"id":1,"content":{"kind":"radio"},"lat":0,"lon":0,"zoom":1,
            "name":null,"follow":null,"selected":null,"filter":{},"tree":null,"news":null}"#;
        assert!(
            serde_json::from_str::<Pane>(json).is_err(),
            "a pane kind nothing draws must be refused by name, not quietly become a map"
        );
    }

    /// **One arrangement, two spellings** (#218).
    ///
    /// A scene's tiling names **indices into `pane`** — a file is written and read whole — and a projection's names
    /// **ids**, because a client holds it across a close. Both are read from the wall's one tree, so a client that
    /// has one can translate it with the other. The day the two pane orders disagree, this fails, rather than a
    /// phone drawing the right arrangement of the wrong panes.
    #[test]
    fn the_scene_and_the_projection_carry_one_arrangement() {
        use crate::ui::State;
        use crate::ui::view::{Dir, Layout, Shape};

        let mut state = State::default();
        let a = state.focused();
        let camera = state.camera_of(a);
        let b = state.split_pane(a, camera).expect("a second pane");
        let c = state.split_pane(b, camera).expect("a third pane");
        // Side by side, then stacked: a shape a row of three would not describe.
        let shape = Shape::Split {
            dir: Dir::Horizontal,
            ratio: 0.5,
            a: Box::new(Shape::Leaf(a)),
            b: Box::new(Shape::Split {
                dir: Dir::Vertical,
                ratio: 0.5,
                a: Box::new(Shape::Leaf(b)),
                b: Box::new(Shape::Leaf(c)),
            }),
        };
        *state.layout_mut().expect("the wall has a layout") =
            Layout::from_shape(shape).expect("a tiling of the three panes it has");

        let scene = state.scene();
        let wall = crate::ui::projection::of(&state);
        let saved = scene.workspace[0]
            .tiling
            .clone()
            .expect("the scene carries the tiling");
        assert!(
            saved.pane.is_none(),
            "the scene's root is a split in this wall, not a leaf"
        );

        // The translation a client makes: the scene's indices, through the projection's pane order.
        let ids: Vec<ViewId> = wall.workspaces[0]
            .panes
            .iter()
            .map(|pane| pane.id)
            .collect();
        assert_eq!(
            ids,
            scene.workspace[0]
                .pane
                .iter()
                .map(|pane| pane.id)
                .collect::<Vec<_>>(),
            "an index in a scene counts the panes in the projection's order, or nothing translates"
        );
        let back = crate::ui::saved::load_shape(&saved, &ids).expect("a shape of those ids");
        assert_eq!(
            wall.workspaces[0].tiling,
            Some(crate::ui::projection::tiling_of(&back)),
            "the scene's tiling, read with the projection's ids, is the projection's tiling"
        );
    }
}
