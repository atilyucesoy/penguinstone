## 1. Accessor Method Tests

- [x] 1.1 Add test_entities_accessor - verify entities() returns EntityManager reference
- [x] 1.2 Add test_entities_mut_accessor - verify entities_mut() allows entity creation
- [x] 1.3 Add test_game_entity_id_accessors - verify set/get game_entity_id
- [x] 1.4 Add test_local_player_id_accessors - verify set/get local_player_id
- [x] 1.5 Add test_account_ids_accessors - verify set/get account_ids (Some and None cases)

## 2. Player Lookup Method Tests

- [x] 2.1 Add test_local_player_mut_exists - verify returns mutable ref when local player exists
- [x] 2.2 Add test_local_player_mut_none - verify returns None when no local player
- [x] 2.3 Add test_player_by_number_mut_exists - verify returns mutable ref for existing player
- [x] 2.4 Add test_player_by_number_mut_none - verify returns None for non-existent player

## 3. Merge Player Logic Tests

- [x] 3.1 Add test_merge_player_entity_id_preference - non-zero entity_id wins
- [x] 3.2 Add test_merge_player_number_valid_wins - player_number 1-8 preferred over >8
- [x] 3.3 Add test_merge_player_number_existing_valid_kept - existing valid number not overwritten
- [x] 3.4 Add test_merge_player_hero_entity_set - hero_entity_id set if missing
- [x] 3.5 Add test_merge_player_hero_entity_kept - existing hero_entity_id not overwritten
- [x] 3.6 Add test_merge_player_hero_card_set - hero_card_id set if missing
- [x] 3.7 Add test_merge_player_name_real_preferred - real name replaces "Player N"
- [x] 3.8 Add test_merge_player_name_real_kept - existing real name not overwritten
- [x] 3.9 Add test_merge_player_leaderboard_update - non-zero leaderboard_place updates
- [x] 3.10 Add test_merge_player_is_local_propagates - is_local=true propagates

## 4. Opponent Names Tests

- [x] 4.1 Add test_opponent_names_excludes_local - local player excluded from result
- [x] 4.2 Add test_opponent_names_excludes_invalid - player_number >8 excluded
- [x] 4.3 Add test_opponent_names_deduplicates_by_hero_entity - prefers entry with hero_entity_id

## 5. Verification

- [x] 5.1 Run cargo test to verify all new tests pass
- [x] 5.2 Run cargo tarpaulin --lib and verify game_state.rs >= 80% coverage (achieved 98.6%!)
- [x] 5.3 Run cargo clippy to check for any warnings
