# Transfer Actions

## Shared component

`src/ui/components/transfer_actions.rs` composes the NSH `Button` primitive into a two-control row. Pause changes to Resume when paused; Cancel keeps the same dimensions. Compact rows use 44 × 44 px controls and the full progress footer uses 48 × 48 px controls, with an 8 px gap and 16 px icons.

## Styling and accessibility

- Pause/Resume uses the elevated surface; Cancel uses the destructive surface and a stronger destructive hover color.
- Both controls have active feedback, a visible keyboard focus ring and translated accessibility labels (`Pause`, `Resume`, `Cancel transfer` / Vietnamese equivalents).
- NSH Button owns keyboard press behavior and disabled/accessibility semantics. The app supplies the icon, colors and dimensions.
- The controls stay adjacent in a single row, have equal sizes in each context and remain inside the transfer card/footer layout.

## Behavior by context

- Transfer rows update the paused identifier and open a confirmation dialog when Cancel is pressed.
- The active Send Files progress screen toggles the session's simulated pause state and cancels that local simulated session directly.
- These actions affect preview/simulation state only; no network transfer is implemented.

## Accepted transfer footer

`src/ui/send/approved.rs` renders the accepted-session Pause/Resume and Stop controls as a compact, right-aligned fit-content group. Desktop and mobile use 48 px touch targets, localized intrinsic labels, a lime Pause/Resume pill, and a pink Stop pill. The controls remain disabled until the transfer engine exposes real pause/resume/cancel commands; styling does not simulate support.

English labels are `Pause`, `Resume`, and `Stop`; Vietnamese labels are `Tạm dừng`, `Tiếp tục`, and `Dừng`.
