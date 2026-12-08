//! Entity system for tracking Hearthstone game objects.
//!
//! Every object in a Hearthstone game (cards, players, heroes, etc.)
//! is represented as an entity with a unique ID and a set of tags.

use std::collections::HashMap;

use crate::core::game_tag::GameTag;

/// A unique identifier for an entity within a game.
pub type EntityId = i32;

/// Represents a single game entity.
///
/// Entities are the fundamental building blocks of Hearthstone's
/// game state. Each entity has a unique ID and stores its properties
/// as tag-value pairs.
#[derive(Debug, Clone, PartialEq)]
pub struct Entity {
    /// Unique identifier for this entity within the game.
    id: EntityId,
    /// Card ID (database ID string, e.g., "TB_BaconShop_HERO_01").
    card_id: Option<String>,
    /// Tag values stored for this entity.
    tags: HashMap<GameTag, i32>,
}

impl Entity {
    /// Creates a new entity with the given ID.
    #[must_use]
    pub fn new(id: EntityId) -> Self {
        Self {
            id,
            card_id: None,
            tags: HashMap::new(),
        }
    }

    /// Returns the entity's unique ID.
    #[must_use]
    pub fn id(&self) -> EntityId {
        self.id
    }

    /// Returns the entity's card ID, if set.
    #[must_use]
    pub fn card_id(&self) -> Option<&str> {
        self.card_id.as_deref()
    }

    /// Sets the entity's card ID.
    pub fn set_card_id(&mut self, card_id: impl Into<String>) {
        self.card_id = Some(card_id.into());
    }

    /// Gets the value of a tag, if present.
    #[must_use]
    pub fn get_tag(&self, tag: GameTag) -> Option<i32> {
        self.tags.get(&tag).copied()
    }

    /// Sets a tag value.
    pub fn set_tag(&mut self, tag: GameTag, value: i32) {
        self.tags.insert(tag, value);
    }

    /// Removes a tag value entirely (mapper tests use this for negative
    /// fixtures).
    pub fn remove_tag(&mut self, tag: &GameTag) {
        self.tags.remove(tag);
    }

    /// Checks if a boolean tag is set to true (value > 0).
    #[must_use]
    pub fn has_tag(&self, tag: GameTag) -> bool {
        self.get_tag(tag).is_some_and(|v| v > 0)
    }

    /// Returns the entity's zone (HAND, PLAY, DECK, etc.).
    #[must_use]
    pub fn zone(&self) -> Option<i32> {
        self.get_tag(GameTag::Zone)
    }

    /// Returns the entity's controller (player ID).
    #[must_use]
    pub fn controller(&self) -> Option<i32> {
        self.get_tag(GameTag::Controller)
    }

    /// Returns the entity's attack value.
    #[must_use]
    pub fn attack(&self) -> i32 {
        self.get_tag(GameTag::Atk).unwrap_or(0)
    }

    /// Returns the entity's health value.
    #[must_use]
    pub fn health(&self) -> i32 {
        self.get_tag(GameTag::Health).unwrap_or(0)
    }

    /// Returns whether this entity has taunt.
    #[must_use]
    pub fn has_taunt(&self) -> bool {
        self.has_tag(GameTag::Taunt)
    }

    /// Returns whether this entity has divine shield.
    #[must_use]
    pub fn has_divine_shield(&self) -> bool {
        self.has_tag(GameTag::DivineShield)
    }

    /// Returns whether this entity is golden (premium).
    #[must_use]
    pub fn is_golden(&self) -> bool {
        self.has_tag(GameTag::Premium)
    }
}

/// Manages all entities in a game.
///
/// The `EntityManager` provides methods for creating, retrieving,
/// and querying entities during a game session.
#[derive(Debug, Default)]
pub struct EntityManager {
    entities: HashMap<EntityId, Entity>,
}

impl EntityManager {
    /// Creates a new, empty entity manager.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Gets an entity by ID, if it exists.
    #[must_use]
    pub fn get(&self, id: EntityId) -> Option<&Entity> {
        self.entities.get(&id)
    }

    /// Gets a mutable reference to an entity by ID.
    #[must_use]
    pub fn get_mut(&mut self, id: EntityId) -> Option<&mut Entity> {
        self.entities.get_mut(&id)
    }

    /// Creates a new entity with the given ID, or returns existing.
    pub fn get_or_create(&mut self, id: EntityId) -> &mut Entity {
        self.entities.entry(id).or_insert_with(|| Entity::new(id))
    }

    /// Returns the number of entities.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entities.len()
    }

    /// Returns whether there are no entities.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    /// Clears all entities (for game reset).
    pub fn clear(&mut self) {
        self.entities.clear();
    }

    /// Returns an iterator over all entities.
    pub fn iter(&self) -> impl Iterator<Item = &Entity> {
        self.entities.values()
    }

    /// Finds entities matching a predicate.
    pub fn find<F>(&self, predicate: F) -> impl Iterator<Item = &Entity>
    where
        F: Fn(&Entity) -> bool,
    {
        self.entities.values().filter(move |e| predicate(e))
    }

    /// Finds entities in a specific zone.
    pub fn in_zone(&self, zone: i32) -> impl Iterator<Item = &Entity> {
        self.find(move |e| e.zone() == Some(zone))
    }

    /// Finds entities controlled by a specific player.
    pub fn controlled_by(&self, player_id: i32) -> impl Iterator<Item = &Entity> {
        self.find(move |e| e.controller() == Some(player_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_entity_creation() {
        let entity = Entity::new(1);
        assert_eq!(entity.id(), 1);
        assert!(entity.card_id().is_none());
    }

    #[test]
    fn test_entity_tags() {
        let mut entity = Entity::new(1);
        entity.set_tag(GameTag::Health, 5);
        entity.set_tag(GameTag::Atk, 3);
        entity.set_tag(GameTag::Taunt, 1);

        assert_eq!(entity.health(), 5);
        assert_eq!(entity.attack(), 3);
        assert!(entity.has_taunt());
        assert!(!entity.has_divine_shield());
    }

    #[test]
    fn test_entity_card_id() {
        let mut entity = Entity::new(1);
        entity.set_card_id("TB_BaconShop_HERO_01");
        assert_eq!(entity.card_id(), Some("TB_BaconShop_HERO_01"));
    }

    #[test]
    fn test_entity_manager() {
        let mut manager = EntityManager::new();
        assert!(manager.is_empty());

        let entity = manager.get_or_create(1);
        entity.set_tag(GameTag::Zone, 1);

        assert_eq!(manager.len(), 1);
        assert!(manager.get(1).is_some());
        assert!(manager.get(2).is_none());
    }

    #[test]
    fn test_entity_manager_queries() {
        let mut manager = EntityManager::new();

        // Create some entities
        let e1 = manager.get_or_create(1);
        e1.set_tag(GameTag::Zone, 1);
        e1.set_tag(GameTag::Controller, 1);

        let e2 = manager.get_or_create(2);
        e2.set_tag(GameTag::Zone, 1);
        e2.set_tag(GameTag::Controller, 2);

        let e3 = manager.get_or_create(3);
        e3.set_tag(GameTag::Zone, 2);
        e3.set_tag(GameTag::Controller, 1);

        // Test zone query
        let in_zone_1: Vec<_> = manager.in_zone(1).collect();
        assert_eq!(in_zone_1.len(), 2);

        // Test controller query
        let player_1: Vec<_> = manager.controlled_by(1).collect();
        assert_eq!(player_1.len(), 2);
    }
}
