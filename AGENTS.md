# Dosend agent instructions

Follow the project architecture, security, Rust/Native Shell, documentation, and testing rules in [specs/AGENTS.md](specs/AGENTS.md).

## Platform support

- Develop Dosend so it can run on macOS, Windows, Linux, Android, and iOS; keep shared code portable and isolate native differences behind platform adapters.
- During agent development, verify UI and runtime behavior on Windows only. The user will verify the other operating systems.
- Do not launch or inspect an Android emulator or device for verification. Report non-Windows runtime behavior as unverified unless the user has verified it.

## Build output hygiene

- Keep package outputs in one stable folder per target OS under `.nsh/out/` (`windows`, `android`, `macos`, `linux`, `ios`). Write each newer package into the same target folder so it replaces the previous version instead of creating versioned or diagnostic output folders. Remove stale files in that target folder only after verifying they are no longer needed.
- Remove obsolete generated package folders after confirming their contents are no longer needed. Preserve NSH's working caches and generated platform files required by the toolchain.

## Dialog footer buttons

- On mobile and desktop, place every dialog footer button in one horizontal row aligned to the right. Size each button to its own content plus padding; do not use full-width, flex-grow, or fixed/shared widths for these buttons.

## Buttons, tabs, and contrast

- Build every clickable button with the Native Shell `nsh_base::button()` component and every navigation tab with `nsh_base::tab()`; do not simulate buttons with clickable views.
- Keep buttons fit to their content. Set touch area and spacing with padding; do not assign fixed button widths or heights or make buttons flex-grow/full-width.
- Use semantic colors with readable contrast: light foreground on dark surfaces, dark foreground on neon/light surfaces, white foreground on red cancel/destructive actions, and dark foreground on neon accept/primary actions.
- Keep each control's hover color within the same hue and slightly lighter than its current background. An active neon tab/button must stay a lighter neon on hover, never switch to black or another unrelated color.
- Use padding to preserve comfortable touch targets on mobile; do not use fixed button dimensions to create them.

## Native Shell Development Rules

- Use the official NSH MCP Server (`nsh-preview`) to consult Native Shell documentation before implementing or modifying UI components.
- Follow the official NSH Coding and Design Skills.
- Prefer built-in Native Shell components over custom implementations.
- Never invent undocumented Native Shell APIs, properties, events, or components.
- Verify API compatibility against the project's installed NSH version and local `.nsh/types` declarations.
- Treat MCP documentation as a reference, not a replacement for local type checking.
- Use the NSH CLI to build, run, test, and validate the application.
- Preserve the existing Dosend Colorful Bento design system.
- Follow the platform verification requirements defined in AGENTS.md.
- Split large implementations into focused modules.
- Keep every maintained source file at or below 600 lines.
- Always update relevant specifications after implementation.