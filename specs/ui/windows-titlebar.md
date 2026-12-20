# Windows Title Bar

## Structure

Dosend sets `TitleBarStyle::Hidden` and reserves a 44 px bar. The visible bar is rendered by `src/ui/desktop.rs`: the app logo/name and localized tagline are on the left; native caption-control space is reserved on the right via `nsh_core::element::desktop::title_bar().right`. The standard Windows title bar is hidden, and no second set of controls is drawn.

## Controls and interaction

NSH 0.7.2 draws the Windows caption controls over the app surface. Its source uses 46 logical px per control and centers the glyphs in the configured title-bar height. The three controls remain Minimize, Maximize/Restore and Close. Windows still performs resize-border hit testing and Snap layouts over Maximize; the `windowDrag` region keeps native move, double-click maximize/restore and right-click system menu behavior.

Dosend explicitly sets the NSH Windows appearance to Dark, so minimize/maximize/restore/close glyphs render white. Minimize and maximize backgrounds are transparent normally, use a subtle white overlay on hover, and a separate subdued overlay while pressed. Close uses the Windows red hover color `#C42B1C` and a slightly translucent pressed state. NSH slightly dims inactive-window controls. These states come from the version-matched Windows chrome implementation rather than a Dosend-drawn control.

## Styling boundary

`TitleBarOptions` in NSH 0.7.2 exposes title-bar style, height and control offset, not per-control foreground/background colors. Setting the NSH app appearance to Dark makes its native caption glyphs white while the hidden-title-bar path removes the stock Windows bar. Dosend styles its own 44 px title-bar surface and leaves caption hit testing, glyph rendering and hover feedback to NSH; it does not overlay duplicate buttons.

References: [NSH Windows documentation](https://nsh.dev/docs/windows/) and the installed `nsh-platform-windows-0.7.2/src/chrome.rs` (`draw`, `BUTTON_WIDTH`, `caption_height`).
