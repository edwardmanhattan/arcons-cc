//! **The chain editor's model** — the forest as cards, a tidy-tree layout, the force, and the
//! keyboard map.
//!
//! Nothing here draws and nothing here reads the wire: the screen turns these answers into elements.
//! The layout is computed from the detail every time it is asked for, so no node's screen position is
//! ever stored beside the data — a reload that reorders the tree cannot leave a node where the data
//! did not put it.
//!
//! The node's three drawings are decided here too. A **post** has a commander (or a position title)
//! and no hull; a **hull** has an `id_unit`; a **slot** has neither and draws dashed. Absence stays
//! absent all the way to the card: a vacant post draws no invented name, an absent rank is not zero.
//!
//! The layout is this module's sibling of the wall's `ui::tree::layout`, not a call into it: an
//! operation card carries a hull line the wall's plate cannot measure, and this geometry is pinned
//! by its own centring, non-overlap and empty-forest tests.

use std::collections::HashMap;

use arcons_cc::ui::Rect;

use crate::wire::{OperationDetail, OperationNodeSummary};
use arcons_cc::tokens;

/// What a node draws as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A post in the chain: a commander and no hull.
    Post,
    /// A hull placed in a slot.
    Hull,
    /// A slot with neither a hull nor a commander.
    Slot,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Post => "Post",
            Kind::Hull => "Hull",
            Kind::Slot => "Empty slot",
        }
    }

    fn card_tag(self) -> &'static str {
        match self {
            Kind::Post => "",
            Kind::Hull => "HULL",
            Kind::Slot => "EMPTY",
        }
    }
}

/// The kind the wire's fields imply. `position_title` and the echelon are post facts, so a vacant
/// post with a title is still a solid post; only a node with no post facts and no hull is a slot.
pub fn kind(node: &OperationNodeSummary) -> Kind {
    if node.id_unit.is_some() {
        return Kind::Hull;
    }
    if node.id_commander.is_some()
        || node.commander_name.is_some()
        || node.position_title.is_some()
        || node.echelon_name.is_some()
        || node.echelon_rank.is_some()
    {
        return Kind::Post;
    }
    Kind::Slot
}

/// The name a card leads with: the hull's `unit_name` when one is placed, else the node's `name`.
pub fn card_name(node: &OperationNodeSummary) -> &str {
    if kind(node) == Kind::Hull {
        node.unit_name.as_deref().unwrap_or(&node.name)
    } else {
        &node.name
    }
}

/// The echelon line, or no line when the wire has neither a name nor a rank. A rank prints as the
/// number the wire sent; it is never defaulted to zero.
pub fn echelon_line(node: &OperationNodeSummary) -> Option<String> {
    match (&node.echelon_name, node.echelon_rank) {
        (Some(name), Some(rank)) => Some(format!("{name} · {rank}")),
        (Some(name), None) => Some(name.clone()),
        (None, Some(rank)) => Some(rank.to_string()),
        (None, None) => None,
    }
}

/// The hull line: the unit's name and hull number when they are on the wire. A hull with neither
/// draws no line rather than a made-up one.
pub fn hull_line(node: &OperationNodeSummary) -> Option<String> {
    node.id_unit?;
    match (&node.unit_name, &node.hull_number) {
        (Some(unit), Some(hull)) if unit == card_name(node) => Some(format!("Hull {hull}")),
        (Some(unit), Some(hull)) => Some(format!("{unit} · Hull {hull}")),
        (Some(unit), None) => Some(unit.clone()),
        (None, Some(hull)) => Some(format!("Hull {hull}")),
        (None, None) => None,
    }
}

/// How many lines a card draws. The plate's height is this count, so a card is never clipped to keep
/// a constant.
pub fn line_count(node: &OperationNodeSummary) -> usize {
    let mut lines = 1; // the name
    if node.position_title.is_some() {
        lines += 1;
    }
    if node.commander_name.is_some() {
        lines += 1;
    }
    if echelon_line(node).is_some() {
        lines += 1;
    }
    if hull_line(node).is_some() {
        lines += 1;
    }
    if kind(node) == Kind::Slot {
        lines += 1; // "Empty slot"
    }
    lines
}

/// The card's height in the tree's own points.
pub fn plate_height(node: &OperationNodeSummary) -> f32 {
    let lines = line_count(node) as f32;
    tokens::GAP * 2.0 + lines * tokens::TREE_LINE + (lines - 1.0) * tokens::CARD_GAP
}

/// One node, placed in the tree's own points.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub id: i64,
    pub parent: Option<i64>,
    pub depth: usize,
    pub rect: Rect,
}

/// One parent-to-child elbow: down from the parent's edge, across at the bus, down to the child.
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub from: i64,
    pub to: i64,
    pub points: Vec<[f32; 2]>,
}

/// A drawn forest: every node, every connector, and the box they need.
#[derive(Debug, Clone, PartialEq)]
pub struct Tree {
    pub nodes: Vec<Placed>,
    pub links: Vec<Link>,
    pub width: f32,
    pub height: f32,
}

impl Tree {
    /// The node under a point in the tree's own points. The edges belong to the node they open.
    pub fn at(&self, point: [f32; 2]) -> Option<i64> {
        self.nodes
            .iter()
            .find(|node| node.rect.contains((point[0], point[1])))
            .map(|node| node.id)
    }

    /// The placed node with this id.
    pub fn node(&self, id: i64) -> Option<&Placed> {
        self.nodes.iter().find(|node| node.id == id)
    }
}

/// Where every node and every connector goes.
///
/// A node sits over the middle of its children, and a leaf takes the next slot in reading order —
/// the tidy-tree shape the wall already draws an order of battle with. Sibling subtrees never
/// overlap because a parent is centred inside its own children's span, which is the subtree's span.
/// `nodes` is the wire's **forest**: every root sits side by side, never under an invented root.
pub fn layout(nodes: &[OperationNodeSummary]) -> Tree {
    let mut placed = Vec::new();
    let mut links = Vec::new();
    let tops = row_tops(nodes);
    let mut cursor = 0.0;
    for root in nodes {
        place(root, 0, None, &mut cursor, &tops, &mut placed, &mut links);
    }

    let (mut left, mut right) = (f32::MAX, f32::MIN);
    for node in &placed {
        left = left.min(node.rect.x);
        right = right.max(node.rect.right());
    }
    if placed.is_empty() {
        left = 0.0;
        right = tokens::TREE_NODE_W;
    }
    let width = (right - left).max(tokens::TREE_NODE_W);
    let shift_x = (width - (right - left)) / 2.0 - left;
    for node in &mut placed {
        node.rect.x += shift_x;
    }
    for link in &mut links {
        for point in &mut link.points {
            point[0] += shift_x;
        }
    }

    let height = placed
        .iter()
        .map(|node| node.rect.bottom())
        .fold(0.0_f32, f32::max)
        .max(tokens::GAP * 2.0 + tokens::TREE_LINE);
    Tree {
        nodes: placed,
        links,
        width,
        height,
    }
}

/// The y each level starts at: each level is as tall as its tallest card, and levels are a row gap
/// apart.
fn row_tops(nodes: &[OperationNodeSummary]) -> Vec<f32> {
    fn measure(node: &OperationNodeSummary, depth: usize, rows: &mut Vec<f32>) {
        if rows.len() <= depth {
            rows.resize(depth + 1, 0.0);
        }
        rows[depth] = rows[depth].max(plate_height(node));
        for child in &node.children {
            measure(child, depth + 1, rows);
        }
    }
    let mut rows = Vec::new();
    for root in nodes {
        measure(root, 0, &mut rows);
    }
    let mut tops = Vec::with_capacity(rows.len());
    let mut y = 0.0;
    for height in rows {
        tops.push(y);
        y += height + tokens::TREE_ROW_GAP;
    }
    tops
}

/// Place one node and its subtree; answer the node's centre-x, which its parent is centred on.
fn place(
    node: &OperationNodeSummary,
    depth: usize,
    parent: Option<i64>,
    cursor: &mut f32,
    tops: &[f32],
    placed: &mut Vec<Placed>,
    links: &mut Vec<Link>,
) -> f32 {
    let mut centres = Vec::with_capacity(node.children.len());
    for child in &node.children {
        centres.push(place(
            child,
            depth + 1,
            Some(node.id),
            cursor,
            tops,
            placed,
            links,
        ));
    }
    let centre = match (centres.first(), centres.last()) {
        (Some(first), Some(last)) => (first + last) / 2.0,
        _ => {
            let left = *cursor;
            *cursor += tokens::TREE_NODE_W + tokens::TREE_COL_GAP;
            left + tokens::TREE_NODE_W / 2.0
        }
    };
    let rect = Rect {
        x: centre - tokens::TREE_NODE_W / 2.0,
        y: tops.get(depth).copied().unwrap_or(0.0),
        w: tokens::TREE_NODE_W,
        h: plate_height(node),
    };
    placed.push(Placed {
        id: node.id,
        parent,
        depth,
        rect,
    });
    for child in &node.children {
        if let Some(placed_child) = placed.iter().find(|candidate| candidate.id == child.id) {
            links.push(Link {
                from: node.id,
                to: child.id,
                points: elbow(rect, placed_child.rect),
            });
        }
    }
    centre
}

/// The orthogonal elbow from a parent's bottom edge to a child's top edge, through a bus halfway
/// between the two levels.
fn elbow(parent: Rect, child: Rect) -> Vec<[f32; 2]> {
    let x0 = parent.x + parent.w / 2.0;
    let y0 = parent.y + parent.h;
    let x1 = child.x + child.w / 2.0;
    let y1 = child.y;
    let bus = (y0 + y1) / 2.0;
    vec![[x0, y0], [x0, bus], [x1, bus], [x1, y1]]
}

/// The card's fields, cloned out of the detail so the canvas' content closure can own them.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub id: i64,
    pub kind: Kind,
    pub name: String,
    pub title: Option<String>,
    pub commander: Option<String>,
    pub echelon: Option<String>,
    pub hull: Option<String>,
    pub accessible: String,
}

impl Card {
    fn of(node: &OperationNodeSummary) -> Self {
        Self {
            id: node.id,
            kind: kind(node),
            name: card_name(node).to_string(),
            title: node.position_title.clone(),
            commander: node.commander_name.clone(),
            echelon: echelon_line(node),
            hull: hull_line(node),
            accessible: accessible_name(node),
        }
    }

    /// The word in the card's corner, empty for a post.
    pub fn tag(&self) -> &'static str {
        self.kind.card_tag()
    }
}

/// Every card in the forest, by node id.
pub fn cards(nodes: &[OperationNodeSummary]) -> HashMap<i64, Card> {
    let mut cards = HashMap::new();
    fn walk(nodes: &[OperationNodeSummary], cards: &mut HashMap<i64, Card>) {
        for node in nodes {
            cards.insert(node.id, Card::of(node));
            walk(&node.children, cards);
        }
    }
    walk(nodes, &mut cards);
    cards
}

/// What a screen reader hears for a node.
pub fn accessible_name(node: &OperationNodeSummary) -> String {
    match kind(node) {
        Kind::Hull => format!("{}, hull slot", card_name(node)),
        Kind::Slot => format!("{}, empty slot", node.name),
        Kind::Post => {
            let mut parts = vec![node.name.clone()];
            if let Some(title) = &node.position_title {
                parts.push(title.clone());
            }
            if let Some(commander) = &node.commander_name {
                parts.push(format!("commanded by {commander}"));
            }
            parts.join(", ")
        }
    }
}

/// The first root's id, which a fresh editor selects.
pub fn first_root(nodes: &[OperationNodeSummary]) -> Option<i64> {
    nodes.first().map(|node| node.id)
}

/// Find a node at any depth.
pub fn find(nodes: &[OperationNodeSummary], id: i64) -> Option<&OperationNodeSummary> {
    for node in nodes {
        if node.id == id {
            return Some(node);
        }
        if let Some(found) = find(&node.children, id) {
            return Some(found);
        }
    }
    None
}

/// The first node with this name, at any depth. Used after an add so the server's new id is
/// selected even though the optimistic node had a local one.
pub fn find_by_name<'a>(
    nodes: &'a [OperationNodeSummary],
    name: &str,
) -> Option<&'a OperationNodeSummary> {
    for node in nodes {
        if node.name == name {
            return Some(node);
        }
        if let Some(found) = find_by_name(&node.children, name) {
            return Some(found);
        }
    }
    None
}

/// The parent of a node, if it is not a root.
pub fn parent_of(nodes: &[OperationNodeSummary], id: i64) -> Option<&OperationNodeSummary> {
    for node in nodes {
        if node.children.iter().any(|child| child.id == id) {
            return Some(node);
        }
        if let Some(found) = parent_of(&node.children, id) {
            return Some(found);
        }
    }
    None
}

/// The siblings of a node, roots included. `None` when the node is not in this forest.
pub fn siblings(nodes: &[OperationNodeSummary], id: i64) -> Option<&[OperationNodeSummary]> {
    if nodes.iter().any(|node| node.id == id) {
        return Some(nodes);
    }
    parent_of(nodes, id).map(|parent| parent.children.as_slice())
}

/// The keyboard's step: where a key moves the selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
}

/// Where a key moves the selection. `None` means the key changes nothing (the top of a sibling run,
/// a root's Left, a leaf's Right), so the screen can consume it without inventing a move.
pub fn step(nodes: &[OperationNodeSummary], selected: i64, nav: Nav) -> Option<i64> {
    let siblings = siblings(nodes, selected)?;
    let index = siblings.iter().position(|node| node.id == selected)?;
    match nav {
        Nav::Up => index.checked_sub(1).map(|at| siblings[at].id),
        Nav::Down => siblings.get(index + 1).map(|node| node.id),
        Nav::Home => siblings.first().map(|node| node.id),
        Nav::End => siblings.last().map(|node| node.id),
        Nav::Left => parent_of(nodes, selected).map(|parent| parent.id),
        Nav::Right => find(nodes, selected)
            .and_then(|node| node.children.first())
            .map(|child| child.id),
    }
}

/// How many nodes the forest holds, at every depth.
pub fn count_nodes(nodes: &[OperationNodeSummary]) -> usize {
    nodes
        .iter()
        .map(|node| 1 + count_nodes(&node.children))
        .sum()
}

/// How many roots the forest has.
pub fn count_roots(nodes: &[OperationNodeSummary]) -> usize {
    nodes.len()
}

/// One rostered hull's place in the operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForceStatus {
    /// The hull is in the tree, with a commander.
    Placed,
    /// The hull is not in any node.
    Unplaced,
    /// The hull is in the tree, but its node names no commander.
    NoCommander,
}

impl ForceStatus {
    pub fn label(self) -> &'static str {
        match self {
            ForceStatus::Placed => "Placed",
            ForceStatus::Unplaced => "Unplaced",
            ForceStatus::NoCommander => "No commander",
        }
    }
}

/// One row of the force tray.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForceRow {
    pub id_unit: i64,
    pub name: String,
    pub hull_number: Option<String>,
    pub commander: Option<String>,
    pub status: ForceStatus,
}

impl ForceRow {
    /// The hull number as the tray draws it: a dash when the roster has none, never a blank.
    pub fn hull_label(&self) -> String {
        self.hull_number.clone().unwrap_or_else(|| "—".to_string())
    }
}

/// The force tray's rows and counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Force {
    pub rows: Vec<ForceRow>,
    pub rostered: usize,
    pub placed: usize,
    pub unplaced: usize,
}

impl Force {
    /// The counts in the tray's words.
    pub fn counts_label(&self) -> String {
        format!(
            "{} rostered · {} placed · {} unplaced",
            self.rostered, self.placed, self.unplaced
        )
    }
}

/// Read the force from the detail. A placed hull's commander is the node's `commander_name`; an
/// unplaced hull waits for the commander read that arrives with the readiness ticket.
pub fn force(detail: &OperationDetail) -> Force {
    let placed = placed_units(&detail.nodes);
    let mut rows = Vec::with_capacity(detail.units.len());
    for unit in &detail.units {
        let node = placed.get(&unit.id_unit).copied();
        let commander = node.and_then(|node| node.commander_name.clone());
        let status = match node {
            None => ForceStatus::Unplaced,
            Some(_) if commander.is_some() => ForceStatus::Placed,
            Some(_) => ForceStatus::NoCommander,
        };
        rows.push(ForceRow {
            id_unit: unit.id_unit,
            name: unit.name.clone(),
            hull_number: unit.hull_number.clone(),
            commander,
            status,
        });
    }
    let placed_count = rows
        .iter()
        .filter(|row| row.status != ForceStatus::Unplaced)
        .count();
    Force {
        rows,
        rostered: detail.units.len(),
        placed: placed_count,
        unplaced: detail.units.len() - placed_count,
    }
}

/// The nodes that hold a rostered hull, by unit id. A hull placed twice is one hull.
fn placed_units(nodes: &[OperationNodeSummary]) -> HashMap<i64, &OperationNodeSummary> {
    let mut placed = HashMap::new();
    fn walk<'a>(
        nodes: &'a [OperationNodeSummary],
        placed: &mut HashMap<i64, &'a OperationNodeSummary>,
    ) {
        for node in nodes {
            if let Some(id_unit) = node.id_unit {
                placed.entry(id_unit).or_insert(node);
            }
            walk(&node.children, placed);
        }
    }
    walk(nodes, &mut placed);
    placed
}

/// The open operation's selection. The detail is the wire's; the selection is a node **id**, so a
/// rebuild that reorders the forest keeps the same node selected.
#[derive(Debug, Clone, PartialEq)]
pub struct Editor {
    pub detail: OperationDetail,
    pub selected: Option<i64>,
}

impl Editor {
    /// A fresh editor with the first root selected.
    pub fn new(detail: OperationDetail) -> Self {
        let selected = first_root(&detail.nodes);
        Self { detail, selected }
    }

    /// Replace the detail after a read, keeping the selected node when it still exists.
    pub fn replace(&mut self, detail: OperationDetail) {
        let selected = self
            .selected
            .filter(|id| find(&detail.nodes, *id).is_some())
            .or_else(|| first_root(&detail.nodes));
        self.detail = detail;
        self.selected = selected;
    }

    /// Put back the operation a failed write replaced, keeping the selection it had. This is the
    /// same rule a successful whole-operation answer uses: the node is an id, not an index.
    pub fn restore(&mut self, previous: OperationDetail, selected: Option<i64>) {
        self.detail = previous;
        self.selected = selected
            .filter(|id| find(&self.detail.nodes, *id).is_some())
            .or_else(|| first_root(&self.detail.nodes));
    }

    /// Select a node by id; false when the id is not in this forest.
    pub fn select(&mut self, id: i64) -> bool {
        if find(&self.detail.nodes, id).is_some() {
            self.selected = Some(id);
            true
        } else {
            false
        }
    }

    /// Apply one keyboard step. True when the selection moved.
    pub fn navigate(&mut self, nav: Nav) -> bool {
        let Some(selected) = self.selected else {
            return false;
        };
        match step(&self.detail.nodes, selected, nav) {
            Some(next) if next != selected => {
                self.selected = Some(next);
                true
            }
            _ => false,
        }
    }

    /// The selected node.
    pub fn selected_node(&self) -> Option<&OperationNodeSummary> {
        self.selected.and_then(|id| find(&self.detail.nodes, id))
    }
}

/// How a person stands relative to the node being appointed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommanderRelation {
    /// Commands nothing in this operation; appointable anywhere.
    Free,
    /// Already commands an ancestor or a direct child on the same vertical line; appointable.
    OnChain,
    /// Commands another branch (or a grandchild below the node); disabled.
    Elsewhere,
}

/// The picker's answer for one person and one target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommanderRank {
    pub relation: CommanderRelation,
    /// The branch named when the person is elsewhere.
    pub branch: Option<String>,
    /// The nodes to light: the person's existing line and the target, with the path between them.
    pub line: Vec<i64>,
}

/// The nodes a person commands, at any depth, in the wire's order.
pub fn appointments(nodes: &[OperationNodeSummary], person: i64) -> Vec<i64> {
    fn walk(nodes: &[OperationNodeSummary], person: i64, out: &mut Vec<i64>) {
        for node in nodes {
            if node.id_commander == Some(person) {
                out.push(node.id);
            }
            walk(&node.children, person, out);
        }
    }
    let mut out = Vec::new();
    walk(nodes, person, &mut out);
    out
}

/// Whether `ancestor` is strictly above `id`.
pub fn is_ancestor(nodes: &[OperationNodeSummary], ancestor: i64, id: i64) -> bool {
    if ancestor == id {
        return false;
    }
    match parent_of(nodes, id) {
        Some(parent) => parent.id == ancestor || is_ancestor(nodes, ancestor, parent.id),
        None => false,
    }
}

/// How many edges from the root.
fn depth(nodes: &[OperationNodeSummary], id: i64) -> Option<usize> {
    find(nodes, id)?;
    let mut depth = 0;
    let mut current = id;
    while let Some(parent) = parent_of(nodes, current) {
        depth += 1;
        current = parent.id;
    }
    Some(depth)
}

/// The ids from `top` down to `bottom`, inclusive. `top` must be an ancestor of `bottom`.
fn path_ids(nodes: &[OperationNodeSummary], top: i64, bottom: i64) -> Vec<i64> {
    let mut line = vec![bottom];
    let mut current = bottom;
    while current != top {
        let Some(parent) = parent_of(nodes, current) else {
            break;
        };
        line.push(parent.id);
        current = parent.id;
    }
    line.reverse();
    line
}

/// Whether every id in the set lies on one root-to-leaf path (no siblings, no two branches).
fn one_vertical_line(nodes: &[OperationNodeSummary], ids: &[i64]) -> bool {
    for (index, a) in ids.iter().enumerate() {
        for b in &ids[index + 1..] {
            if !is_ancestor(nodes, *a, *b) && !is_ancestor(nodes, *b, *a) {
                return false;
            }
        }
    }
    true
}

/// Classify one person against one existing target node.
pub fn classify_commander(
    nodes: &[OperationNodeSummary],
    target: i64,
    person: i64,
) -> CommanderRank {
    let Some(target_node) = find(nodes, target) else {
        return CommanderRank {
            relation: CommanderRelation::Elsewhere,
            branch: Some("the target is not in this operation".to_string()),
            line: Vec::new(),
        };
    };
    let existing = appointments(nodes, person);
    if existing.is_empty() {
        return CommanderRank {
            relation: CommanderRelation::Free,
            branch: None,
            line: vec![target],
        };
    }

    // A subordinate below the target must be the target's direct child. A grandchild is the
    // contract's 400, so the picker refuses it before the call.
    for id in &existing {
        if is_descendant(nodes, target, *id)
            && parent_of(nodes, *id).map(|parent| parent.id) != Some(target)
        {
            let name = find(nodes, *id)
                .map(|node| node.name.clone())
                .unwrap_or_default();
            return CommanderRank {
                relation: CommanderRelation::Elsewhere,
                branch: Some(name),
                line: existing,
            };
        }
    }

    let mut plus_target = existing.clone();
    if !plus_target.contains(&target) {
        plus_target.push(target);
    }
    if !one_vertical_line(nodes, &plus_target) {
        let branch = existing
            .iter()
            .find(|id| {
                **id != target
                    && !is_ancestor(nodes, **id, target)
                    && !is_descendant(nodes, target, **id)
            })
            .or_else(|| existing.first())
            .and_then(|id| find(nodes, *id))
            .map(|node| node.name.clone());
        return CommanderRank {
            relation: CommanderRelation::Elsewhere,
            branch,
            line: existing,
        };
    }

    let mut top = target;
    let mut bottom = target;
    for id in &plus_target {
        if depth(nodes, *id).unwrap_or(0) < depth(nodes, top).unwrap_or(0) {
            top = *id;
        }
        if depth(nodes, *id).unwrap_or(0) > depth(nodes, bottom).unwrap_or(0) {
            bottom = *id;
        }
    }
    let line = if is_ancestor(nodes, top, bottom) || top == bottom {
        path_ids(nodes, top, bottom)
    } else {
        vec![target_node.id]
    };
    CommanderRank {
        relation: CommanderRelation::OnChain,
        branch: None,
        line,
    }
}

/// Classify a person against a post that does not exist yet, under `parent`. The virtual post is
/// inserted into a copy of the forest so the same line rule answers the add dialog.
pub fn classify_new_post(
    nodes: &[OperationNodeSummary],
    parent: Option<i64>,
    person: i64,
) -> CommanderRank {
    let mut with_new = nodes.to_vec();
    let id = next_temp_id(&with_new);
    if add_node(&mut with_new, parent, id, "New post".to_string(), None).is_err() {
        return CommanderRank {
            relation: CommanderRelation::Elsewhere,
            branch: Some("the parent is not in this operation".to_string()),
            line: Vec::new(),
        };
    }
    classify_commander(&with_new, id, person)
}

/// Replace a post's commander. The picker never clears one.
pub fn set_commander(
    detail: &mut OperationDetail,
    node: i64,
    commander: (i64, String),
) -> Result<(), String> {
    let target = find_mut(&mut detail.nodes, node)
        .ok_or_else(|| "The node is not in this operation.".to_string())?;
    target.id_commander = Some(commander.0);
    target.commander_name = Some(commander.1);
    Ok(())
}

/// Every person who commands a node, in the wire's order.
fn commander_ids(nodes: &[OperationNodeSummary]) -> Vec<i64> {
    fn walk(nodes: &[OperationNodeSummary], out: &mut Vec<i64>) {
        for node in nodes {
            if let Some(id) = node.id_commander
                && !out.contains(&id)
            {
                out.push(id);
            }
            walk(&node.children, out);
        }
    }
    let mut out = Vec::new();
    walk(nodes, &mut out);
    out
}

/// The reason a move would split a commander's line, or `None`. Runs after the structural checks,
/// on a copy of the forest with the move already applied.
pub fn commander_move_reason(
    nodes: &[OperationNodeSummary],
    id: i64,
    parent: Option<i64>,
) -> Option<String> {
    let mut after = nodes.to_vec();
    let node = take_node(&mut after, id)?;
    let mut moved = node;
    moved.parent_id = parent;
    match parent {
        None => after.push(moved),
        Some(parent) => find_mut(&mut after, parent)?.children.push(moved),
    }

    for person in commander_ids(&after) {
        let held = appointments(&after, person);
        if held.len() > 1 && !one_vertical_line(&after, &held) {
            return Some("This move would split a commander's line.".to_string());
        }
        for holder in &after {
            if holder.id_commander != Some(person) {
                continue;
            }
            for subordinate in &held {
                if is_descendant(&after, holder.id, *subordinate)
                    && parent_of(&after, *subordinate).map(|parent| parent.id) != Some(holder.id)
                {
                    return Some("This move would put a commander above a grandchild.".to_string());
                }
            }
        }
    }
    None
}

/// A mutable node at any depth.
pub fn find_mut(nodes: &mut [OperationNodeSummary], id: i64) -> Option<&mut OperationNodeSummary> {
    for node in nodes {
        if node.id == id {
            return Some(node);
        }
        if let Some(found) = find_mut(&mut node.children, id) {
            return Some(found);
        }
    }
    None
}

/// The first node that holds a hull, by unit id.
pub fn find_unit(nodes: &[OperationNodeSummary], id_unit: i64) -> Option<&OperationNodeSummary> {
    for node in nodes {
        if node.id_unit == Some(id_unit) {
            return Some(node);
        }
        if let Some(found) = find_unit(&node.children, id_unit) {
            return Some(found);
        }
    }
    None
}

/// The first node that holds a hull, mutably.
pub fn find_unit_mut(
    nodes: &mut [OperationNodeSummary],
    id_unit: i64,
) -> Option<&mut OperationNodeSummary> {
    for node in nodes {
        if node.id_unit == Some(id_unit) {
            return Some(node);
        }
        if let Some(found) = find_unit_mut(&mut node.children, id_unit) {
            return Some(found);
        }
    }
    None
}

/// Whether `id` is inside `ancestor`'s subtree (not counting the ancestor itself).
pub fn is_descendant(nodes: &[OperationNodeSummary], ancestor: i64, id: i64) -> bool {
    fn walk(nodes: &[OperationNodeSummary], id: i64) -> bool {
        for node in nodes {
            if node.id == id || walk(&node.children, id) {
                return true;
            }
        }
        false
    }
    find(nodes, ancestor).is_some_and(|node| walk(&node.children, id))
}

/// A fresh local id for an optimistic node, before the server names it.
pub fn next_temp_id(nodes: &[OperationNodeSummary]) -> i64 {
    fn lowest(nodes: &[OperationNodeSummary], at: i64) -> i64 {
        nodes
            .iter()
            .fold(at, |at, node| lowest(&node.children, at.min(node.id)))
    }
    lowest(nodes, 0).min(0) - 1
}

/// Add a node under `parent`, or as a root when `parent` is absent. The caller has already
/// checked that a post names a commander and that a slot does not.
pub fn add_node(
    nodes: &mut Vec<OperationNodeSummary>,
    parent: Option<i64>,
    id: i64,
    name: String,
    commander: Option<(i64, String)>,
) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("A node needs a name.".to_string());
    }
    let node = OperationNodeSummary {
        id,
        parent_id: parent,
        name,
        icon: None,
        note: None,
        id_unit_hierarchy: None,
        position_title: None,
        echelon_name: None,
        echelon_rank: None,
        id_unit: None,
        unit_name: None,
        hull_number: None,
        id_commander: commander.as_ref().map(|(id, _)| *id),
        commander_name: commander.map(|(_, name)| name),
        children: Vec::new(),
    };
    match parent {
        None => nodes.push(node),
        Some(parent) => {
            let target = find_mut(nodes, parent)
                .ok_or_else(|| "The parent is not in this operation.".to_string())?;
            target.children.push(node);
        }
    }
    Ok(())
}

/// The reason a node cannot be deleted, or `None` when it can.
pub fn delete_reason(nodes: &[OperationNodeSummary], id: i64) -> Option<String> {
    let Some(node) = find(nodes, id) else {
        return Some("The node is not in this operation.".to_string());
    };
    if node.children.is_empty() {
        None
    } else {
        Some("Remove or move its children first.".to_string())
    }
}

/// Delete a leaf. A node with children is refused rather than silently orphaning them.
pub fn delete_node(nodes: &mut Vec<OperationNodeSummary>, id: i64) -> Result<(), String> {
    if let Some(reason) = delete_reason(nodes, id) {
        return Err(reason);
    }
    take_node(nodes, id)
        .map(|_| ())
        .ok_or_else(|| "The node is not in this operation.".to_string())
}

/// The reason a node cannot move under `parent`.
pub fn reparent_reason(nodes: &[OperationNodeSummary], id: i64, parent: i64) -> Option<String> {
    if id == parent {
        return Some("A node cannot be its own parent.".to_string());
    }
    let Some(node) = find(nodes, id) else {
        return Some("The node is not in this operation.".to_string());
    };
    let Some(target) = find(nodes, parent) else {
        return Some("The parent is not in this operation.".to_string());
    };
    if is_descendant(nodes, id, parent) {
        return Some("A node cannot move under one of its own children.".to_string());
    }
    if node.parent_id == Some(parent) {
        return Some("The node is already under that parent.".to_string());
    }
    if let (Some(parent_rank), Some(node_rank)) = (target.echelon_rank, node.echelon_rank)
        && parent_rank <= node_rank
    {
        return Some(format!(
            "The parent ranks {parent_rank}; it must rank above {node_rank}."
        ));
    }
    commander_move_reason(nodes, id, Some(parent))
}

/// Move a node under a parent. The server still owns the commander-chain rule; this pre-check
/// answers only what the loaded tree knows (self, descendant, rank).
pub fn reparent_node(
    nodes: &mut Vec<OperationNodeSummary>,
    id: i64,
    parent: i64,
) -> Result<(), String> {
    if let Some(reason) = reparent_reason(nodes, id, parent) {
        return Err(reason);
    }
    let mut node =
        take_node(nodes, id).ok_or_else(|| "The node is not in this operation.".to_string())?;
    node.parent_id = Some(parent);
    let target = find_mut(nodes, parent)
        .ok_or_else(|| "The parent is not in this operation.".to_string())?;
    target.children.push(node);
    Ok(())
}

/// The reason a node cannot be lifted to a root.
pub fn lift_reason(nodes: &[OperationNodeSummary], id: i64) -> Option<String> {
    let Some(node) = find(nodes, id) else {
        return Some("The node is not in this operation.".to_string());
    };
    if parent_of(nodes, id).is_none() && node.parent_id.is_none() {
        Some("The node is already a root.".to_string())
    } else {
        commander_move_reason(nodes, id, None)
    }
}

/// Lift a node to the top level.
pub fn lift_node(nodes: &mut Vec<OperationNodeSummary>, id: i64) -> Result<(), String> {
    if let Some(reason) = lift_reason(nodes, id) {
        return Err(reason);
    }
    let mut node =
        take_node(nodes, id).ok_or_else(|| "The node is not in this operation.".to_string())?;
    node.parent_id = None;
    nodes.push(node);
    Ok(())
}

/// The reason a hull cannot be put in a node.
pub fn place_reason(detail: &OperationDetail, node: i64, unit: i64) -> Option<String> {
    let Some(target) = find(&detail.nodes, node) else {
        return Some("The node is not in this operation.".to_string());
    };
    if target.id_commander.is_some() || target.commander_name.is_some() {
        return Some("This node names a commander; clear the commander first.".to_string());
    }
    if target.id_unit.is_some() {
        return Some("This slot already holds a hull.".to_string());
    }
    if !detail.units.iter().any(|row| row.id_unit == unit) {
        return Some("That hull is not on the roster.".to_string());
    }
    if find_unit(&detail.nodes, unit).is_some() {
        return Some("That hull is already in the tree.".to_string());
    }
    None
}

/// Put a roster hull in a slot. The slot's commander is inherited from the hull, not set here.
pub fn place_unit(detail: &mut OperationDetail, node: i64, unit: i64) -> Result<(), String> {
    if let Some(reason) = place_reason(detail, node, unit) {
        return Err(reason);
    }
    let roster = detail
        .units
        .iter()
        .find(|row| row.id_unit == unit)
        .cloned()
        .ok_or_else(|| "That hull is not on the roster.".to_string())?;
    let target = find_mut(&mut detail.nodes, node)
        .ok_or_else(|| "The node is not in this operation.".to_string())?;
    target.id_unit = Some(unit);
    target.unit_name = Some(roster.name);
    target.hull_number = roster.hull_number;
    Ok(())
}

/// The reason a hull cannot be detached from a node.
pub fn detach_reason(detail: &OperationDetail, node: i64) -> Option<String> {
    let Some(target) = find(&detail.nodes, node) else {
        return Some("The node is not in this operation.".to_string());
    };
    if target.id_unit.is_none() {
        Some("This node holds no hull.".to_string())
    } else {
        None
    }
}

/// Detach the hull from a node; the slot stays.
pub fn detach_unit(detail: &mut OperationDetail, node: i64) -> Result<(), String> {
    if let Some(reason) = detach_reason(detail, node) {
        return Err(reason);
    }
    let target = find_mut(&mut detail.nodes, node)
        .ok_or_else(|| "The node is not in this operation.".to_string())?;
    target.id_unit = None;
    target.unit_name = None;
    target.hull_number = None;
    target.id_commander = None;
    target.commander_name = None;
    Ok(())
}

/// The reason a hull cannot be removed from the roster.
pub fn remove_unit_reason(detail: &OperationDetail, unit: i64) -> Option<String> {
    if !detail.units.iter().any(|row| row.id_unit == unit) {
        return Some("That hull is not on the roster.".to_string());
    }
    if find_unit(&detail.nodes, unit).is_some() {
        return Some("Detach the hull first; it is still in the tree.".to_string());
    }
    None
}

/// Take a hull off the roster. A placed hull is refused.
pub fn remove_unit(detail: &mut OperationDetail, unit: i64) -> Result<(), String> {
    if let Some(reason) = remove_unit_reason(detail, unit) {
        return Err(reason);
    }
    detail.units.retain(|row| row.id_unit != unit);
    Ok(())
}

/// Change a node's name, icon and note. Empty text clears an optional field.
pub fn patch_node(
    nodes: &mut [OperationNodeSummary],
    id: i64,
    name: &str,
    icon: &str,
    note: &str,
) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("A node needs a name.".to_string());
    }
    let node =
        find_mut(nodes, id).ok_or_else(|| "The node is not in this operation.".to_string())?;
    node.name = name.to_string();
    node.icon = (!icon.trim().is_empty()).then(|| icon.to_string());
    node.note = (!note.trim().is_empty()).then(|| note.to_string());
    Ok(())
}

/// Remove a node and its subtree from wherever it hangs, without touching the caller's vector
/// until the node is found.
fn take_node(nodes: &mut Vec<OperationNodeSummary>, id: i64) -> Option<OperationNodeSummary> {
    if let Some(index) = nodes.iter().position(|node| node.id == id) {
        return Some(nodes.remove(index));
    }
    for node in nodes {
        if let Some(found) = take_node(&mut node.children, id) {
            return Some(found);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: i64, name: &str, children: Vec<OperationNodeSummary>) -> OperationNodeSummary {
        OperationNodeSummary {
            id,
            parent_id: None,
            name: name.to_string(),
            icon: None,
            note: None,
            id_unit_hierarchy: None,
            position_title: None,
            echelon_name: None,
            echelon_rank: None,
            id_unit: None,
            unit_name: None,
            hull_number: None,
            id_commander: None,
            commander_name: None,
            children,
        }
    }

    #[test]
    fn a_rank_is_never_defaulted_to_zero_and_a_commander_is_never_a_blank() {
        let empty = node(1, "Gugus", vec![]);
        assert_eq!(echelon_line(&empty), None);
        assert_eq!(hull_line(&empty), None);
        assert_eq!(line_count(&empty), 2, "the name and 'Empty slot'");
        assert_eq!(kind(&empty), Kind::Slot);

        let mut post = node(2, "Gugus 1", vec![]);
        post.position_title = Some("Komandan".to_string());
        assert_eq!(kind(&post), Kind::Post);
        assert_eq!(echelon_line(&post), None, "a missing rank is not rank 0");
        assert_eq!(line_count(&post), 2);
    }

    #[test]
    fn a_hull_line_names_the_hull_it_has() {
        let mut hull = node(3, "KRI X", vec![]);
        hull.id_unit = Some(101);
        hull.unit_name = Some("KRI X".to_string());
        hull.hull_number = Some("123".to_string());
        assert_eq!(kind(&hull), Kind::Hull);
        assert_eq!(hull_line(&hull).as_deref(), Some("Hull 123"));
        assert_eq!(line_count(&hull), 2);
    }

    #[test]
    fn a_forest_with_no_node_still_has_a_box() {
        let tree = layout(&[]);
        assert!(tree.nodes.is_empty());
        assert!(tree.width >= tokens::TREE_NODE_W);
        assert!(tree.height > 0.0);
    }
}
