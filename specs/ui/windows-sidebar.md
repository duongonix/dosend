# Windows Sidebar

- The Dosend brand appears once, in the custom 44 px title bar. Sidebar logo, wordmark, wrapper, reserved height and brand spacing are removed.
- The sidebar is 236 px wide and uses the existing sidebar surface with 14 px padding. Home, Transfers, History, Devices and Settings begin directly at its top.
- Each navigation item is 45 px high with 5 px between items, 12 px horizontal inner padding, 19 px icon and 10 px corner radius. The existing selected surface/accent style is preserved.
- Navigation and the local-device preview card are children of a full-height column using `justify_between`, keeping the card anchored at the bottom rather than placing it directly after the links.
- This is a Windows desktop change. Dosend branding on Android Home is unchanged.
