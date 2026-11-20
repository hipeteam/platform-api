# Accessibility Guide - Bonkimals

## Color Blind Support
- **High Contrast Mode**: Toggle in Pause Settings
  - Safe‑color badge: thick black border, white background, black text
  - Zone‑shrink alert: red border, white text
  - Kill‑feed icons: white border, increased opacity
- **Safe Color Labels**: Always show letter label (R, G, B) + glyph icon
- **Avoid**: Using color alone to convey state (combine with text/icon)

## Control Remapping
- **How to remap**: Pause Settings → Controls → "Remap Buttons"
  1. Select action (e.g., "Jump", "Grab", "Skill")
  2. Press desired key or gamepad button
  3. Mapping saved to `localStorage` under key `bonkimals_keymap_v1`
- **Reset to default**: Button available in same section
- **Persistence**: Mapping survives browser restart, per user

## Motion Reduction
- **Toggle**: `reducedMotion` in Pause Settings or lobby character tab
- **Effects when enabled**:
  - Phase banner transition: `transition: none`
  - LinearProgress animation: `transition: none`
  - Emote wheel reduce motion where applicable
  - Camera orbit: disable subtle sway animation
- **Purpose**: Reduce motion sickness for vestibular disorder players

## Screen Reader Support
- All HUD elements have `aria-label` or accessible text
- Emote wheel buttons have descriptive `aria-label`
- Key hint `kbd` elements have `user-select: none` but are readable
- Room code copy button has accessible tooltip

## Keyboard Navigation
- Lobby tabs navigate with `Tab`/`Shift+Tab`
- Chip selections in settings respond to `Enter`/`Space`
- Emote wheel chips focusable for keyboard users
- Dialog modals trap focus appropriately

## Recommended Settings for Accessibility
1. Enable `reducedMotion` if prone to motion sickness
2. Turn on `highContrast` mode if color blind
3. Customize button remapping for personal comfort
4. Use touch HUD on mobile devices if precision mouse control difficult