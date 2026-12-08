## 1. API Client Extension

- [x] 1.1 Add CompositionGuide and related data structures to hsreplay.rs
- [x] 1.2 Implement get_composition_guides() method in HSReplayClient
- [x] 1.3 Add card reference parsing utility function
- [x] 1.4 Add unit tests for composition guide deserialization
- [x] 1.5 Add unit tests for card reference parsing

## 2. ViewModel Implementation

- [x] 2.1 Create composition_viewmodel.rs with CompositionGuideDisplay struct
- [x] 2.2 Implement CompositionGuidesViewModel with state management
- [x] 2.3 Add loading/error/ready state handling
- [x] 2.4 Implement tier grouping logic for compositions
- [x] 2.5 Add card name resolution from DBF IDs (stripped via parse functions)

## 3. Panel Implementation

- [x] 3.1 Create panels/composition_guides.rs with basic panel structure
- [x] 3.2 Implement Panel trait for CompositionGuidesPanel
- [x] 3.3 Add tier-grouped composition list rendering
- [x] 3.4 Implement tier badge color coding (S/A/B/C/D)
- [x] 3.5 Add card reference highlighting in guide text (stripped for clean display)
- [x] 3.6 Implement loading/error/empty states
- [x] 3.7 Add CSS styling for composition guides panel

## 4. Message Handling

- [x] 4.1 Add CompositionCommand variants to viewmodel.rs UiCommand enum
- [x] 4.2 Wire up composition guides panel in main.rs connect_activate
- [x] 4.3 Add composition guides fetch at application startup
- [x] 4.4 Handle CompositionCommand messages in main event loop
- [x] 4.5 Add panel visibility toggle handling

## 5. Integration

- [x] 5.1 Register composition panel with PanelContainer
- [ ] 5.2 Add composition guides toggle to config (future keyboard shortcut) - DEFERRED
- [x] 5.3 Verify panel visibility respects bg_active flag (inherits from overlay)
- [ ] 5.4 Test end-to-end with live HSReplay API - AWAITING USER TEST

## 6. Documentation & Cleanup

- [x] 6.1 Update module documentation (lib.rs exports)
- [x] 6.2 Add inline documentation for public APIs
- [x] 6.3 Update docs/features.md with composition guides feature
- [x] 6.4 Run rust-skills review - Fixed 4 clippy warnings (unnecessary casts, field_reassign_with_default)
