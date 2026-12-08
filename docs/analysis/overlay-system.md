# Overlay System Analysis

This document analyzes the overlay system in Hearthstone Deck Tracker (HDT), focusing on how UI elements are positioned over the game window, with emphasis on Battlegrounds-specific overlays.

## Overview

HDT's overlay system creates a transparent window that floats above the game, displaying contextual information. The system is built on WPF (Windows Presentation Foundation) with extensive Win32 API integration.

## Architecture

### Core Components

| Component | File | Purpose |
|-----------|------|---------|
| `OverlayWindow` | `Windows/OverlayWindow.xaml[.cs]` | Main transparent window |
| `Core` | `Core.cs` | Application singleton, access to `Game` and `Overlay` |
| `GameV2` | `Hearthstone/GameV2.cs` | Game state model with ViewModels |
| `GameEventHandler` | `GameEventHandler.cs` | Processes log events, triggers UI updates |
| `User32` | `Utility/User32.cs` | Windows API interop |

### Design Pattern

The overlay uses **MVVM (Model-View-ViewModel)**:

- **Views**: XAML controls in `Controls/Overlay/`
- **ViewModels**: Classes inheriting from `ViewModel` base class
- **Binding**: WPF data binding with `INotifyPropertyChanged`

## Window Management

### Finding the Game Window

**File**: `Utility/User32.cs:155`

```csharp
public static IntPtr GetHearthstoneWindow()
{
    if (_hsWindow == IntPtr.Zero || !User32.IsWindow(_hsWindow))
        _hsWindow = FindWindow("UnityWndClass", "Hearthstone");
    return _hsWindow;
}
```

**Key details**:
- Window class: `UnityWndClass`
- Window title: `Hearthstone`
- Caches handle, re-finds if invalid

### Getting Window Coordinates

**File**: `Utility/User32.cs:170`

```csharp
public static bool GetHearthstoneRect(bool dpiScaling, out RECT rect)
{
    var handle = GetHearthstoneWindow();
    if (handle == IntPtr.Zero)
    {
        rect = default;
        return false;
    }
    
    GetClientRect(handle, out rect);
    ClientToScreen(handle, ref rect);
    
    if (dpiScaling)
        ApplyDpiScaling(ref rect);
    
    return true;
}
```

### Window Position Tracking

HDT hooks window events to track game window movement:

```csharp
// OverlayWindow.xaml.cs
SetWinEventHook(
    EVENT_OBJECT_LOCATIONCHANGE,
    EVENT_OBJECT_LOCATIONCHANGE,
    IntPtr.Zero,
    _winEventProc,
    0, 0,
    WINEVENT_OUTOFCONTEXT
);
```

### Overlay Window Styles

```csharp
// Extended window styles for overlay behavior
const int WsExTransparent = 0x00000020;   // Click-through
const int WsExToolWindow = 0x00000080;    // No taskbar button
const int WsExNoActivate = 0x08000000;    // Never receives focus
```

## Coordinate System

### The 4:3 UI Problem

Hearthstone's UI is designed for 4:3 aspect ratio. On wider screens, black bars appear on sides. HDT must account for this when positioning elements.

### Screen Ratio Calculation

```csharp
// OverlayWindow
public double ScreenRatio => (4.0 / 3.0) / (ActualWidth / ActualHeight);
```

- If screen is 16:9 (1.77): ScreenRatio ≈ 0.75
- If screen is 4:3 (1.33): ScreenRatio = 1.0

### GetScaledXPos Formula

**File**: `Utility/Helper.cs:427`

```csharp
public static double GetScaledXPos(double left, int width, double ratio)
    => (width * ratio * left) + (width * (1 - ratio) / 2);
```

**Purpose**: Converts normalized X position (0.0-1.0) to pixel coordinates, accounting for aspect ratio letterboxing.

**Parameters**:
- `left`: Normalized position (0.0 = left edge, 1.0 = right edge)
- `width`: Overlay width in pixels
- `ratio`: ScreenRatio calculated above

**Example**:
- Screen: 1920x1080 (16:9)
- ScreenRatio: 0.75
- Position `left = 0.5` (center):
  - `(1920 * 0.75 * 0.5) + (1920 * 0.25 / 2)`
  - `= 720 + 240 = 960` (center pixel)

### Auto-Scaling

```csharp
// OverlayWindow.Update.cs
AutoScaling = Math.Max(0.8, Math.Min(1.3, Height / 1080.0));
```

UI elements scale based on screen height relative to 1080p, clamped between 0.8x and 1.3x.

## OverlayElementBehavior System

### Purpose

Manages positioning, animation, and visibility of overlay elements uniformly.

### Key Properties

| Property | Type | Description |
|----------|------|-------------|
| `GetTop` | `Func<double>` | Returns top position in pixels |
| `GetLeft` | `Func<double>` | Returns left position in pixels |
| `GetRight` | `Func<double>` | Returns right position in pixels |
| `GetBottom` | `Func<double>` | Returns bottom position in pixels |
| `GetScaling` | `Func<double>` | Returns scale factor |
| `AnchorSide` | `Side` | Which corner to anchor (Top, Right, Bottom, Left) |
| `Entrance` | `AnimationType` | Animation for showing (Bounce, Slide, Instant) |
| `Exit` | `AnimationType` | Animation for hiding |
| `HideCallback` | `Action` | Called when element is hidden |

### Example: Hero Picking Behavior

**File**: `Windows/OverlayWindow.xaml.cs:327-340`

```csharp
_bgsHeroPickingBehavior = new OverlayElementBehavior(BattlegroundsHeroPicking)
{
    GetLeft = () => Helper.GetScaledXPos((1 - 0.65) / 2, (int)Width, ScreenRatio),
    GetTop = () => Height * 0.15,
    GetScaling = () => AutoScaling,
    AnchorSide = Side.Left,
    HideCallback = () => BattlegroundsHeroPickingViewModel.Reset()
};
```

## RegionDrawer - Card Positioning

### Purpose

Calculates rectangular regions for cards, heroes, trinkets, etc. Used for:
- Opacity masking (hiding overlay behind cards)
- Hit-test regions for mouse detection

### Key Constants

```csharp
private const double BaseHeight = 1080.0;
private const double CardHeight = 0.39;  // 39% of screen height
private const double CardAspectRatio = 28 / (CardHeight * 100);

// Battlegrounds-specific
private const double BgHeroPickHeroWidth = 0.1725;
private const double BgHeroPickHeroXSpacing = 0.0635;
private const double TrinketHeight = 0.365;
```

### DrawCardRegion Method

```csharp
public Rect DrawCardRegion(double offsetX, double offsetY, 
                           double cardHeight, double aspectRatio)
{
    var heightScaling = Height / BaseHeight;
    var heightInPixels = cardHeight * heightScaling * BaseHeight;
    var widthInPixels = heightInPixels * aspectRatio;
    
    var normalizedHeight = heightInPixels / Height;
    var normalizedWidth = widthInPixels / Width;
    
    var posX = Helper.GetScaledXPos(offsetX, (int)Width, ScreenRatio) / Width;
    var posY = offsetY;
    
    return new Rect(posX, posY, normalizedWidth, normalizedHeight);
}
```

## Click-Through System

### The Problem

Overlay must be:
- Visible over the game
- Interactive when hovering UI elements
- Click-through when not hovering (so clicks reach game)

### Solution: Dynamic Click-Through Toggle

**File**: `Windows/OverlayWindow.MouseOverDetection.cs`

```csharp
private void SetClickthrough(bool clickthrough)
{
    var hwnd = new WindowInteropHelper(this).Handle;
    var style = GetWindowLong(hwnd, GWL_EXSTYLE);
    
    if (clickthrough)
        SetWindowLong(hwnd, GWL_EXSTYLE, style | WsExTransparent);
    else
        SetWindowLong(hwnd, GWL_EXSTYLE, style & ~WsExTransparent);
}
```

### Custom Mouse Detection

Uses 60Hz update loop in `StartInteractivityUpdates()`:

1. Get cursor position via `GetCursorPos()`
2. Check if cursor is over any interactive element
3. Toggle click-through state accordingly

### Attached Properties for Interactivity

**File**: `Utility/OverlayExtensions.cs`

```csharp
public static readonly DependencyProperty IsOverlayHitTestVisibleProperty;
public static readonly DependencyProperty IsOverlayHoverVisibleProperty;
```

Elements can opt-in to interactivity:
```xml
<Button overlay:OverlayExtensions.IsOverlayHitTestVisible="True" />
```

## Battlegrounds Overlay Panels

### Complete List

| Panel | ViewModel | Purpose |
|-------|-----------|---------|
| `BattlegroundsHeroPicking` | `BattlegroundsHeroPickingViewModel` | Hero selection stats |
| `BattlegroundsSession` | `BattlegroundsSessionViewModel` | Session recap (MMR, games, tribes) |
| `BattlegroundsMinionPinning` | `BattlegroundsMinionPinningViewModel` | Tavern markers panel |
| `BattlegroundsQuestPicking` | `BattlegroundsQuestPickingViewModel` | Quest selection stats |
| `BattlegroundsTrinketPicking` | `BattlegroundsTrinketPickingViewModel` | Trinket selection stats |
| `BattlegroundsInspiration` | `BattlegroundsInspirationViewModel` | Inspiration overlay |
| `BattlegroundsMinions` | `BattlegroundsMinionsViewModel` | Minion browser by tier/type |
| `BobsBuddyPanel` | (inline) | Combat simulation results |
| `TurnCounter` | (inline) | Turn number display |
| `BattlegroundsCompositionPopularity` | `BattlegroundsCompositionPopularityViewModel` | Top comps display |
| Various Guides | `BattlegroundsHeroGuideListViewModel`, etc. | Strategy guides |

### Panel Positioning Examples

#### Hero Picking Panel

```csharp
// Centered horizontally, 15% from top
GetLeft = () => Helper.GetScaledXPos((1 - 0.65) / 2, (int)Width, ScreenRatio),
GetTop = () => Height * 0.15,
```

#### Session Panel

```csharp
// Left side, below game UI
GetLeft = () => Helper.GetScaledXPos(0.02, (int)Width, ScreenRatio),
GetTop = () => Height * 0.25,
```

#### Bob's Buddy Panel

```csharp
// Right side, vertically centered
GetRight = () => Width - Helper.GetScaledXPos(0.98, (int)Width, ScreenRatio),
GetTop = () => Height * 0.35,
```

## Event Flow

### Game Start to Hero Picking Display

```
1. LogWatcherManager detects game start
   └── GameEventHandler.HandleGameStart()
       
2. Scene changes to GAMEPLAY
   └── SceneHandler triggers BattlegroundsSessionViewModel.Update()
   
3. Hero picking phase detected
   └── GameEventHandler.SetBattlegroundsHeroPickStatsAsync()
       ├── API call to HSReplay for hero stats
       └── Core.Overlay.ShowBattlegroundsHeroPickingStats()
           └── BattlegroundsHeroPickingViewModel.SetHeroStats()
               └── UI updates via data binding
```

### Shop Card Updates (Minion Pinning)

```
1. ShopCardWatcher detects shop changes
   └── OnShopCardsChanged event
       └── Watchers.cs handles event
           └── Core.Overlay.BattlegroundsMinionPinningViewModel.OnShopChange()
               └── Updates ShopCards collection
                   └── UI reflects pinned/tribe/recommended states
```

### Game End Cleanup

```
1. Game ends detected
   └── GameEventHandler processes end
       ├── Core.Game.BattlegroundsSessionViewModel.OnGameEnd()
       ├── Core.Overlay.BattlegroundsMinionPinningViewModel.Reset()
       ├── Core.Overlay.BattlegroundsHeroPickingViewModel.Reset()
       ├── Core.Overlay.BattlegroundsQuestPickingViewModel.Reset()
       └── Core.Overlay.BattlegroundsTrinketPickingViewModel.Reset()
```

## Animation System

### Animation Types

```csharp
public enum AnimationType { Bounce, Slide, Instant }
```

### OverlayAnimationUtils

```csharp
public static void Show(UIElement element, AnimationType animation)
{
    switch (animation)
    {
        case AnimationType.Bounce:
            // Bouncy fade-in with scale animation
            break;
        case AnimationType.Slide:
            // Slide in from edge
            break;
        case AnimationType.Instant:
            element.Visibility = Visibility.Visible;
            break;
    }
}
```

### FadeAnimation

Used throughout for smooth visibility transitions:

```csharp
FadeAnimation.SetVisibility(BattlegroundsSessionStackPanel, Visibility.Visible);
FadeAnimation.SetVisibility(BattlegroundsSessionStackPanel, Visibility.Collapsed);
```

## Configuration Integration

### Key Overlay Config Properties

| Property | Type | Default | Purpose |
|----------|------|---------|---------|
| `ShowBattlegroundsHeroPicking` | bool | true | Show hero pick stats |
| `ShowSessionRecapMinionsAvailable` | bool | true | Show available tribes |
| `ShowSessionRecapMinionsBanned` | bool | true | Show banned tribes |
| `ShowSessionRecapStartCurrentMMR` | bool | true | Show MMR section |
| `ShowSessionRecapLatestGames` | bool | true | Show recent games |
| `OverlaySessionRecapScaling` | double | 100 | Session panel scale % |
| `TavernMarkersPanelExpanded` | bool | true | Minion pinning expanded |
| `AutoEnableTavernMarkersRecommended` | bool | false | Auto-enable recommendations |

### ConfigWrapper Events

```csharp
// ConfigWrapper.cs
public static event Action? ShowBattlegroundsHeroPickingChanged;

public static bool ShowBattlegroundsHeroPicking
{
    get => Config.Instance.ShowBattlegroundsHeroPicking;
    set
    {
        Config.Instance.ShowBattlegroundsHeroPicking = value;
        Config.Save();
        ShowBattlegroundsHeroPickingChanged?.Invoke();
    }
}
```

## Key Source Files

| Component | File Path | Key Lines |
|-----------|-----------|-----------|
| OverlayWindow | `Windows/OverlayWindow.xaml.cs` | Class definition, behaviors |
| OverlayWindow XAML | `Windows/OverlayWindow.xaml` | UI layout |
| Update Logic | `Windows/OverlayWindow.Update.cs` | Position updates |
| Mouse Detection | `Windows/OverlayWindow.MouseOverDetection.cs` | Click-through logic |
| Element Behavior | `Utility/Overlay/OverlayElementBehavior.cs` | Positioning system |
| Region Drawer | `Utility/RegionDrawer.cs` | Card region calculations |
| Helper | `Utility/Helper.cs` | GetScaledXPos formula |
| User32 | `Utility/User32.cs` | Windows API interop |
| Overlay Extensions | `Utility/OverlayExtensions.cs` | Attached properties |

## Linux Port Considerations

### Windows-Specific Components

| Component | Windows API | Requires Replacement |
|-----------|-------------|---------------------|
| Window finding | `FindWindow("UnityWndClass")` | Yes |
| Window rect | `GetClientRect`, `ClientToScreen` | Yes |
| Position tracking | `SetWinEventHook` | Yes |
| Click-through | `WS_EX_TRANSPARENT` style | Yes |
| DPI awareness | `SetProcessDpiAwareness` | Yes |
| Cursor position | `GetCursorPos` | Yes |

### Linux Alternatives

#### X11

| Windows API | X11 Equivalent |
|-------------|----------------|
| `FindWindow` | `XQueryTree` + `XGetWindowProperty` |
| `GetClientRect` | `XGetWindowAttributes` |
| Window hooks | `XSelectInput` events |
| Click-through | `XShapeCombineRectangles` (input shape) |
| Cursor position | `XQueryPointer` |

#### Wayland (via gtk4-layer-shell)

| Feature | Wayland Approach |
|---------|------------------|
| Overlay positioning | Layer shell protocol |
| Click-through | Input region (limited support) |
| Window tracking | Not directly possible (compositor limitation) |

### Recommended Approach for Linux

#### Using gtk4-layer-shell

```rust
use gtk4_layer_shell::{Layer, LayerShell, Edge};

fn setup_overlay(window: &gtk4::ApplicationWindow) {
    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    window.set_anchor(Edge::Top, true);
    window.set_anchor(Edge::Left, true);
    
    // Set exclusive zone to 0 (don't reserve space)
    window.set_exclusive_zone(0);
    
    // Set keyboard interactivity (none for click-through)
    window.set_keyboard_mode(KeyboardMode::None);
}
```

#### Game Window Detection

Since Wayland doesn't allow window enumeration, alternatives:

1. **Process-based**: Find Hearthstone process, read its window from X11 (if XWayland)
2. **Config-based**: Let user position overlay manually
3. **Monitor-based**: Cover the monitor where game is running

#### Abstract Interface

```rust
pub trait GameWindowTracker {
    fn find_game_window(&mut self) -> Option<WindowHandle>;
    fn get_game_rect(&self) -> Option<Rectangle>;
    fn set_click_through(&self, enabled: bool);
    fn on_window_moved(&self) -> impl Stream<Item = Rectangle>;
}

// X11 implementation
pub struct X11WindowTracker { ... }

// Wayland implementation (limited)
pub struct WaylandWindowTracker { ... }
```

### Positioning System (Portable)

The coordinate math is fully portable:

```rust
/// Convert normalized X position to pixels, accounting for aspect ratio
pub fn get_scaled_x_pos(left: f64, width: i32, screen_ratio: f64) -> f64 {
    (width as f64 * screen_ratio * left) + (width as f64 * (1.0 - screen_ratio) / 2.0)
}

/// Calculate screen ratio for aspect ratio correction
pub fn calculate_screen_ratio(width: f64, height: f64) -> f64 {
    (4.0 / 3.0) / (width / height)
}

/// Calculate auto-scaling factor based on screen height
pub fn calculate_auto_scaling(height: f64) -> f64 {
    (height / 1080.0).clamp(0.8, 1.3)
}
```

### GTK4 Overlay Structure

```rust
use gtk4::prelude::*;
use gtk4::{Application, ApplicationWindow, Overlay, Box, Label};

fn build_ui(app: &Application) {
    let window = ApplicationWindow::new(app);
    
    // Main overlay container
    let overlay = Overlay::new();
    
    // Add battlegrounds panels as overlay children
    let hero_picking = build_hero_picking_panel();
    let session_panel = build_session_panel();
    let bobs_buddy = build_bobs_buddy_panel();
    
    overlay.add_overlay(&hero_picking);
    overlay.add_overlay(&session_panel);
    overlay.add_overlay(&bobs_buddy);
    
    window.set_child(Some(&overlay));
    
    // Position overlays using CSS or layout containers
    hero_picking.set_halign(gtk4::Align::Center);
    hero_picking.set_valign(gtk4::Align::Start);
    hero_picking.set_margin_top(calculate_top_margin());
}
```

### Summary of Porting Strategy

1. **Core positioning math**: Direct port from C# to Rust
2. **Window management**: Abstract behind trait, implement per-platform
3. **UI framework**: GTK4 with gtk4-layer-shell for Wayland overlays
4. **Click-through**: 
   - X11: Input shape regions
   - Wayland: Limited, may need compositor-specific support
5. **Animation**: GTK4 CSS transitions or manual animation with `glib::timeout_add`
6. **Configuration**: Port structure, use JSON/TOML instead of XML
