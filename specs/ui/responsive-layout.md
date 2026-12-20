# Responsive layout

Windows keeps its 236 px sidebar and 44 px custom title bar. The Home screen uses flexible three-column quick-action and nearby-device rows; its main pane scrolls independently when the 28 px padded hero, actions, live nearby section, and 226 px promotion exceed the available height.

Android uses a separate composition rather than scaling the Windows sidebar. Home has a 56 px brand bar, two 108 px Send/Receive actions, four 72 px shortcuts, grouped live device rows, and a 166 px promotion. Home content scrolls above the anchored Home / Transfers / Settings navigation. The root applies NSH safe-area insets.

The design reference is `../images/home.png`. Windows runtime was captured at 1202 × 801; Android targets are 360 × 800, 393 × 852, and 412 × 915 dp. Android runtime comparison remains unverified for this redesign; see [verification](verification.md).
