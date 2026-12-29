# Device visual references

Normal device runs compare exact pixels at ten condition-refinement checkpoints
per project, alongside interaction and transition assertions. References are
separated by OS and project; keep the pinned Playwright version, viewport, theme
and fixture state identical. See CONTRIBUTING.md for deliberate capture/review.

## Parchment and Sealing wax

The theme changes all ten checkpoints in each project. The roster and editor
share warm surfaces, a brass primary action, blue focus and outlined HP. Titled
forms gain a fine rule. The phone WebKit preview keeps the HP checkbox above
the footer in both pending and settled states.

The macOS captures used Playwright 1.65.1 on macOS 27.2.1 arm64 across all
four projects. The first pass used 897f70123 with a stable disabled-button
weight. Only the disabled Start turn and Roll labels and their button bounds
changed from that parent. The phone projects were recaptured on b970b534d
with narrower horizontal button padding to accommodate wider Linux fonts.
Only footer buttons changed in the eight affected phone frames.

The [Linux capture](https://github.com/e-kosten/pf2e-atlas/actions/runs/52172084578)
used the fixture from [PR #593 CI](https://github.com/e-kosten/pf2e-atlas/actions/runs/52171403504),
merge commit 6bbab22a59941140b0e53f5712ba6063689bdc20 for head f8cbab1a0
on Ubuntu 24.04 x64 with Playwright 1.65.1. All 12 interaction tests passed
during capture across the four projects.

Review against main at 5b2860e23 also covered the inset grip focus, fallback
after removal, recovery anchor, Quickened restrictions and turn damage.
Ordinary runs retain exact pixel comparisons and the interaction checks.

## Short encounter roster actions

Short rosters place Add and Roll initiative immediately below the participants.
The condition editor and recovery checkpoints include the roster beside or
behind the active surface. Twenty desktop Chromium and tablet WebKit frames
per platform show the new footer position. The existing phone references still
pass comparison on macOS and showed only minor antialiasing in the Linux capture.

The macOS 27.2.1 arm64 capture used product commit `2ee4354b0` and Playwright
1.65.1, with fixture SHA-256
`9e6a9acb5610b335a7be94c366326107034f7214e93ff919e06b9e6fca75f252`.
All 12 ordinary comparisons passed across the four device projects.

The [Ubuntu 24.04 x64 capture](https://github.com/e-kosten/pf2e-atlas/actions/runs/48899306632)
used Playwright 1.65.1 and the authenticated fixture from
[PR CI](https://github.com/e-kosten/pf2e-atlas/actions/runs/48896570198).
Its merge candidate was `7b39090ca02a309f352926879c852983de45bf54` and the fixture
SHA-256 was `4fbb9f614e5b7bcbcf11d3eaa90a44b2fc06b2def943ead5c2e15de9654ec8da`.
The visible image differences were independently checked against the roster layout.

## Characters menu in global navigation

The Characters menu adds a chevron and moves the neighboring Reference menu on
desktop. Each platform needed 37 updated frames. Three phone WebKit precedence
frames start below the toolbar and are pixel-identical. The reviewed Chromium
differences outside the toolbar are limited to small color changes on existing
edges. Encounter values, focus indicators, and geometry match the previous
references.

The macOS 27.2.1 arm64 capture used commit `aee8f5215` and Playwright 1.65.0.
The fixture SHA-256 was
`cce610dd77e2056b88ccd56a4cf59b7638bf2cdf41691e5b5a61adb18cdc7138`.
All 12 ordinary comparison cases passed across Chromium and WebKit with
snapshot updates disabled.

The [Ubuntu 24.04 x64 capture](https://github.com/e-kosten/pf2e-atlas/actions/runs/47700906693)
used Playwright 1.65.0 and the authenticated fixture from
[PR CI](https://github.com/e-kosten/pf2e-atlas/actions/runs/47699194453).
Its merge candidate was `57982a1b8b5a376c605043b99c16ea917909239b`, with fixture SHA-256
`ded894f07247c025fc6559903a028ab7612b99b9a6a97b18aef8cac880dde9d9`.
The frontend index SHA-256 matches the macOS capture
(`66f26d6438ac7afe83d581422e3ebf630a8781526628ac0d38b878a652e9e5eb`).

## Reference in global navigation

The header includes Reference beside Characters on desktop and in the top row
on phones. Each platform capture updates 37 frames that show the header. The
three phone WebKit precedence frames begin below it and retain their exact
matches. Small Chromium antialiasing differences also appear on a few control
edges.

The macOS 27.2.1 arm64 capture used product commit `1c83a7ab3` and Playwright
1.65.0, with fixture SHA-256
`469f647ea28924df57a12bb44ecb037525ac2788ab2c830d466e324a701867fd` and
frontend index SHA-256
`c4d82c37615715f9ea42928aa76daf5c02089c0d84e0d6c643a4af6ad4f4203d`.
All 17 capture and desktop overlay cases passed.

The Ubuntu 24.04 x64 capture used Playwright 1.65.0 and the authenticated
fixture from [PR CI](https://github.com/e-kosten/pf2e-atlas/actions/runs/46564313645).
Its merge candidate `23f96bfdb53607be36f486fcd9373d8b2a321403` used product
commit `1c83a7ab3` plus the macOS references. The frontend input and bundle
hashes match the macOS capture. The Linux fixture SHA-256 was
`fb608991bd173b31b306daa95de90cd9b9e479bf93e9504b7d291339f12dfef5`.
[Linux capture](https://github.com/e-kosten/pf2e-atlas/actions/runs/46564781092).

## Combined action spacing and quiet encounter sections

These frames preserve both the action group spacing from PR #421 and the empty
Conditions and Trackers sections from PR #424. The macOS frames were captured
from the combined application at `5a1ec53ae`. The Ubuntu frames came from the
verified fixture at `efdc24efa`, which also includes main's 0.1.0 API update.
All 12 capture scenarios passed on each platform. Review covered all 40 frames
per platform against both parent sets, including the changed scroll position
in the phone WebKit precedence views.
[Ubuntu capture](https://github.com/e-kosten/pf2e-atlas/actions/runs/45559091471).

## Action group spacing

The Theme button has a visible outline. The encounter badge, reference button,
HP controls and recovery actions use the ordinary 8 px control gap. The
recovery popover fits the narrower row and stays attached to its trigger after
clearing the effect.

The macOS 27.2.1 arm64 capture used implementation `a8cdacdd7` and Playwright
1.65.0. All 12 scenarios passed during capture. Review covered all 40 frames
across the four browser profiles, including the scrolled phone WebKit view.

The Ubuntu 24.04 x64 capture used the same Playwright version and the verified
fixture from PR merge candidate `649bfc81e` (head `86e2ce10b`). All 12 capture
scenarios passed. Review covered the 40 Linux frames. In desktop Chromium,
the precedence source view also had a 4 × 2 px color difference in the roster,
with a maximum channel difference of 10/255 and the same text and layout.
[Ubuntu visual capture](https://github.com/e-kosten/pf2e-atlas/actions/runs/45523967050).

## Quiet empty encounter sections

Empty Conditions and Trackers show the heading and add button, matching
Adjustments. Removing the placeholder lines also changes the scroll position
in some phone views. The macOS 27.2.1 arm64 references were captured on
application commit `b028f8c0d` with Playwright 1.65.0.
All 16 local condition and adjustment scenarios passed ordinary comparison
and interaction checks across the four device projects. On Ubuntu 24.04 x64,
all 12 condition scenarios passed during capture on merge candidate
`637d62694`. [Linux visual capture](https://github.com/e-kosten/pf2e-atlas/actions/runs/45541241447).

## Compact encounter panels and condition HP choices

These references show compact participants without section links above HP and Turn.
In the Drained preview, the HP table and checkbox have an 8 px gap. On short
screens, focusing Value keeps the selected condition visible when both fit.

All four device projects used Playwright 1.65.0. The macOS 27.2.1 arm64 captures
used commit `1e401dfb5`, and all 12 scenarios passed ordinary comparison against
the reviewed references. On Ubuntu 24.04 x64, the same scenarios passed during
capture using merge candidate `427005102`. [Linux visual capture](https://github.com/e-kosten/pf2e-atlas/actions/runs/45289043246).

## Draft encounter caption in PR #412

PR #412 hid the round number on the Draft caption until the encounter ran.
PR #413 subsequently removed that caption, as documented under [Encounter turn summary](#encounter-turn-summary).
Eight macOS references showed the earlier caption, six in desktop Chromium and
two in tablet WebKit. These were captured on macOS 27.2.1 arm64 with Playwright 1.65.0 at `ddaa2d90a`.
On Ubuntu 24.04, six desktop Chromium and six tablet WebKit frames showed the
caption. Those references came from the
[Linux capture for PR #412](https://github.com/e-kosten/pf2e-atlas/actions/runs/45272875299)
using Playwright 1.65.0 and the PR merge candidate `ea375fc6a`.

## Characters in global navigation

The header now includes Characters after Encounters. On phones the four
destinations fit in one row with tighter spacing. On macOS, all ten desktop Chromium,
phone Chromium and tablet WebKit references show the header, as do four
phone WebKit references. The six phone WebKit frames with the header out of
view kept their existing references.

The macOS 27.2 (26B123) arm64 runs used Playwright 1.65.0. The final
character section hover adjustment was included in the ordinary comparison.

| macOS build | File or input  | SHA-256                                                            |
| ----------- | -------------- | ------------------------------------------------------------------ |
| Capture     | Frontend input | `6731eceb6dab0446c747469e7c1f3f3a1034f874bdcfe42c70039701b9d7e85b` |
| Capture     | Frontend index | `37db636cf1e4a782b0415063f117e05a46e8959934fcc6b1557af07d00f8acd5` |
| Capture     | Fixture        | `19b7b5895a67501b1bb1861962d63df75dd5509d4481072d462cbdec7c48a6aa` |
| Comparison  | Frontend input | `aca3c88c0d2c15742936910554f646dd1ff27bf7916bd0d7f589e05ab490e556` |
| Comparison  | Frontend index | `3900b6a2edf2a1cfaa12fb2eae8fe252e5a706fa37e0ac4914f7d3876e9d7273` |
| Comparison  | Fixture        | `17283d58e075af4762eab886ff251378ca3e04af6255e7459f5329686edcb7e2` |

The Ubuntu 24.04 x64 capture used Playwright 1.65.0 and CI run 44951176812’s
verified fixture. Synthetic merge `49d136a97076d45fac1cbbb588828a66b80be4fb`
contains PR head `0a02a4286cb3cc6b04e1cbe1197202be8f54d0da` and main
`74a469b925720e17fdb200e777a953ac5583f85b`. All 12 capture scenarios passed.
Review covered the new header text and the compact phone spacing. All ten
desktop Chromium, phone Chromium and tablet WebKit frames changed, along with
two phone WebKit reminder frames. The other eight phone WebKit references
passed comparison. [Ubuntu capture 44951546970](https://github.com/e-kosten/pf2e-atlas/actions/runs/44951546970)

| Linux build | File or input  | SHA-256                                                            |
| ----------- | -------------- | ------------------------------------------------------------------ |
| Capture     | Frontend input | `f5bdd41a21ad2eed90c3578469a83479d2ded5f893e8eba5fbccb1eb836a9575` |
| Capture     | Frontend index | `cbb6a3e2977f795461df9a3bd800da8c263efe71ab02bd263790c4a8f53cf6ce` |
| Capture     | Fixture        | `08d27ed0779b66049e364cd6d7919526bb8ef307190a3bf6e9521dfcc813dede` |

## Shared encounter turn action

The phone participant toolbar now shows the same primary play button as the
roster. Draft encounters show Start turn and running encounters show Next turn.
Ten phone Chromium and seven phone WebKit checkpoints show the changed button
or the retained scroll position after the participant reader takes focus. The
condition editor and reminder dialogs follow the reader’s current position.

The local capture used macOS 27.2 (26B123) arm64 and Playwright 1.65.0.
Frontend input SHA-256
`186ae6ed530ed1abd694040b561fbb2c833429c1061e5f84f57dfaf253337236`.
Frontend index SHA-256
`eeddc35b02a7a1e73ca789f2a8bbf3bea8f5a287577e9f251c626cb6bdf3a85f`.
Fixture SHA-256
`08988cd538640b946a1b548ebf331262d2ff662236fde966e4dfe2cea88ae64a`.

The Ubuntu 24.04 x64 capture used Playwright 1.65.0 and the same frontend
input and index. CI run 44946368739 built its fixture from synthetic merge
`3793d6e8194acbd46ade6d22b0b2a97284ef8653`, with the same source tree as
PR head `5e486b69e517f073ee77ca1608973d38e9d7d3ac`. The verified Linux
fixture SHA-256 is
`52ce09caa3f44897e0229916f475a39a9b5d0cd661c1af35526c5786b5f4b731`.
All 12 capture scenarios passed. Seven phone Chromium and six phone WebKit
references changed for the turn button and retained scroll position. The
other 27 frames passed comparison with their previous references.
[Ubuntu capture 44946739019](https://github.com/e-kosten/pf2e-atlas/actions/runs/44946739019)

## PC reference in the encounter inspector

The condition workflows show the new View PC reference button in the encounter
behind their dialogs. The button changes header layout and the retained screen
position in narrow views. Review covered the condition controls and dialog
actions on both platforms. The macOS capture also picks up minor header mark
rendering differences.

- macOS 27.2 (26B123), arm64, Playwright 1.65.0, source
  `9d856fae7fc15aa951db9a75d48026ee1b78c5e1`.
  Fixture SHA-256
  `607e96063068337ab2e452146b4f93bb2159e1dbfa85c29144119da1b2549e3a`.
  Frontend index SHA-256
  `a9da842eb48f3e01808ef99de9ac112074fe11b5281c3bcdb4933ebb749284dd`.
- Ubuntu 24.04 x64, Playwright 1.65.0,
  [capture 44048555449](https://github.com/e-kosten/pf2e-atlas/actions/runs/44048555449).
  The capture used CI run 44045589481's authenticated fixture from the synthetic
  merge commit `dcd6523a23fde60ec5fec9716b371abd2235f36a`.
  Fixture SHA-256
  `99110a03fcffaa6ff34eb1bfea25b976221ce6db42fc347ac148ee869dd1713f`.
  Frontend index SHA-256
  `d485e771a76ca1548c2dbc6bfb624ee19ea7c9151224073f7b13944273621652`.

## Continuous modal height budget

The macOS phone WebKit Quickened dialog falls inside the transition to the
roomier-window inset. The dialog sits 15px lower with the same controls and
content. Only `darwin/phone-webkit/quickened-restrictions.png` changes.

- macOS 27.2 (26B123), arm64, Playwright 1.65.0, source
  `a749e289833dd2a9d4896ef46dd9cb14238125bc`, checkout-local fixture.
  Fixture SHA-256:
  `529dfad262ff4c8311624ac40f31e719013edca1345ce30a11ac025a281dd43e`.
- Frontend index SHA-256:
  `9f3d4d6b0b00ac8f9da03cdace4a3ccba3b1e30e31fd23c2e62c3e8cc18acd1e`.

## Four-point Atlas mark

PR #343 refreshes the header mark in 30 Linux references. The other 10 are
unchanged. The updated images preserve every pixel outside the header mark
region. All 40 frames from the capture match the resulting references under
the ordinary Playwright comparator settings.

[Linux capture 43658597649](https://github.com/e-kosten/pf2e-atlas/actions/runs/43658597649)
used Ubuntu 24.04 x64 and Playwright 1.65.0, with the authenticated fixture
from CI run 43656047497 at merge commit `e8cbb439b21f8182823cd2dc424ea60a08352f76`
(PR head `41775a8b5e9ed76c46b9c4d76ad831028f62d8c5`).

## Inline table damage instructions

The four turn-damage references show the table damage instructions and the
single-event note beside the total. Linux references use Ubuntu 24.04 x64
and Playwright 1.65.0. [Capture 42582153934](https://github.com/e-kosten/pf2e-atlas/actions/runs/42582153934)
used the authenticated fixture from CI run 42580667442, source commit
`cd1289938176130e717819e752ace610e43490d0` (PR head `7709c7192`).
The fixture SHA-256 is
`8a67bc849ddca63ebd9f51be2e25a03523d7bd109507c1a95a083c86a0062139`.

## Active condition control alignment

The shared action columns align the value steppers and row actions across
active conditions. The updated precedence, turn damage, and recovery images
show the resulting name wrapping, focus bounds, and popover anchors. The
ordinary comparison retains its existing assertions and pixel tolerance.

- macOS 27.2 (26B123), arm64, Playwright 1.65.0, source
  `1fedf96a30cd5a39d910bb5b7d3d03b4e49ec620`.
  Fixture SHA-256:
  `5b5fb56da4abb0be5d64addbc7a094f98075a0c811a2701404e7bb132f597ce0`.
- Ubuntu 24.04 x64, Playwright 1.65.0,
  [capture 42535521070](https://github.com/e-kosten/pf2e-atlas/actions/runs/42535521070)
  from the same source using run 42535190147's authenticated fixture.
  Fixture SHA-256:
  `db5023e4847966efebec9ff255785a7f93fcad4952fe77cc8865d98eb5554d24`.

Both use frontend index SHA-256:
`85a1fde68a7d881c56cebfb3402ae944d50c56e2c3e3496379c94c18f00bc9ed`.

## Encounter inspector typography

The visible Turn heading, larger inspector and roster typography, and removed
desktop Participant pane header change the encounter behind the condition
checkpoints. Review covered all 40 pairs per platform across the four projects.
Condition controls, focus cues, and recovery anchors remain visible. All 12
macOS capture cases and all 12 ordinary macOS comparisons passed. The Linux
capture passed all 12 cases. The ordinary comparison keeps its existing
assertions and pixel tolerance.

- macOS 27.2 (26B123), arm64, Playwright 1.65.0, source
  `7bf98618a356e6e947d7e84e449e01700763ca30`.
  Fixture SHA-256:
  `dc202d313716fb390eb8cc97fd065eb63a9c9751ea884ae763d526e45a8a2619`.
- Ubuntu 24.04 x64, Playwright 1.65.0,
  [capture 42515921993](https://github.com/e-kosten/pf2e-atlas/actions/runs/42515921993)
  using CI 42514322353's authenticated fixture, synthetic merge
  `530d6a6c14d1f81ba40b4d29c30a31ec8062b8d4`.
  Fixture SHA-256:
  `8d6fe3b427a3458c6064e2c453d553ccd7358a18192b08b0701cbf31dc6e22c8`.

Both use frontend index SHA-256:
`45175fb2ea99643bfdf5fdab5dfd66655d4c4dc13352b1e8bc8fd9d280ff4736`.

## Dotted action-count explanation

The desktop Quickened dialog leaves the action-count explanation visible behind
it. The resting underline on “4 actions” is now dotted. Only
`desktop-chromium/quickened-restrictions.png` changes on each OS. All 12 ordinary
macOS condition-refinement cases passed across the four device projects.

- macOS 27.2 (26B123), arm64, Playwright 1.65.0, source
  `022ac44b8bf5d951525cf9c2b2bbc478784ced1f`, checkout-local fixture.
- Ubuntu 24.04 x64, Playwright 1.65.0,
  [capture 42418881189](https://github.com/e-kosten/pf2e-atlas/actions/runs/42418881189)
  using CI 42415628031's authenticated fixture, synthetic merge
  `ac953c8dcb7d0d825db2b923342ae8902a22bbd0`.
  Fixture SHA-256:
  `a045fc333b46348605c47eacbb260c8618a72afa9dd402153614b6d3846f8047`.

Both use frontend index SHA-256:
`7ff03ad56dc404ab9478ec6934a0e47d8d56f7cf88dab3a8501f96e17ab6671e`.

## Shared reader typography

Reader outline links now inherit the 16px document size alongside other inline
reader text. The condition checkpoints show those links, or exposed fragments
behind dialogs. Independent review of all 40 before/candidate pairs per platform
found no clipping, content, condition-control or modal-geometry regression.

For each OS, 28 references change: all ten desktop Chromium and ten phone WebKit
frames, plus the source, fallback and two recovery frames for phone Chromium and
tablet WebKit. The other 12 retain their accepted bytes because they pass the
existing comparator. Pixel thresholds and interaction assertions are unchanged.
All 12 capture scenarios passed on each OS; all 12 ordinary macOS comparison
scenarios passed after adoption. Ordinary hosted comparisons remain required.

- macOS 27.2 (26B123), arm64, Playwright 1.65.0, source
  `b361c7d1038e98ca06670d9b96f2ca4bc68c61c5`. Authenticated fixture SHA-256:
  `413f59d50423c501fec6a8c54252e5c5cba28d706e1cf7a99207f31c25a474c6`.
- Ubuntu 24.04 x64, Playwright 1.65.0,
  [capture 42290977712](https://github.com/e-kosten/pf2e-atlas/actions/runs/42290977712)
  using CI 42288811326's authenticated fixture, synthetic merge
  `008bd1763e89129feb795030283c7556d044ff57` (tree identical to the source above).
  Fixture SHA-256:
  `8204718ae4c388cad92b0c343861a43aaac8c8bfe40e54227b85607fbc250d5d`.

Both use frontend index SHA-256:
`0aa8974fde0e095ef940b09d32b6eacdb4dd5919789cb72b94258604cccbfbec`.

## Full Chromium headless mode

Chromium projects use the lockfile-pinned full browser in its new headless mode
instead of the legacy headless shell, avoiding Playwright 1.62's native-tab
regression ([upstream issue](https://github.com/microsoft/playwright/issues/42142)).
Input, interaction and screenshot assertions are unchanged.

- macOS 27.2 (26B123), arm64, Playwright 1.62.1, source
  `7edf04407fa822b4e5f1168d351c245d5d1eee4a`. All six Chromium capture
  scenarios passed against the authenticated checkout-local fixture. Independent
  Astra review of all 20 before/after pairs found only text/icon antialiasing and
  shadow rasterization differences; layout, focus and state remained intact.
  Eight references exceeded the existing comparator and changed; the other
  twelve Chromium and all WebKit references retain their accepted bytes.
  Fixture SHA-256:
  `da72e04b4a7f4919bae4741a1d6923a9af7945d06512195583c2291108dc457a`.
  Frontend index SHA-256:
  `11ee89d445cf0d481a6e8344d1ce5668f72b52537c82fb7821d8d9e918f37dd3`.

- Ubuntu 24.04 x64, Playwright 1.62.1,
  [capture 41988993727](https://github.com/e-kosten/pf2e-atlas/actions/runs/41988993727)
  using CI 41988110353's authenticated fixture, source merge
  `7f285c564bead9456c4e203875993471c0736360`. All 12 capture scenarios passed.
  Independent Astra review of all 20 Chromium pairs found changed wordmark text
  metrics and a one-pixel left shift of desktop navigation; content, focus,
  controls and scroll geometry remained intact. All ten desktop and three phone
  references exceeded the existing comparator and changed. The other seven phone
  references and all WebKit references retain their accepted bytes.
  Fixture SHA-256:
  `329c3b6da2f930b04dc54903bd95b4b89a6ae5fa2a61947e74d1d721eecca987`.
  Frontend index SHA-256:
  `08f3798093adb1e2743fc157eeb367c73d0e44b7c09ab500574ba130ebdd31cc`.
  Ordinary hosted comparisons remain required on the published candidate.

## Integrated inline editing and classification badges

Source `230f8dd1bb1016898fbc957ad11b674073cd888f` combines the shared 32px
badge height with the inline edit cues from main. Independent Astra review covered
all 40 before/after pairs per OS and the live desktop, phone and tablet preview.
All 12 macOS capture scenarios and all 12 ordinary comparisons passed.

- macOS 27.2 (26B123), arm64, Playwright 1.62.1, checkout-local fixture.
- Ubuntu 24.04 x64, Playwright 1.62.1,
  [capture 41971467160](https://github.com/e-kosten/pf2e-atlas/actions/runs/41971467160).
  All 12 capture scenarios passed using CI run 41971041547's authenticated
  fixture, source merge `1ebf9460c38db462fed5bf9a9ae4225b2c65dda2`.
  Fixture binary SHA-256:
  `df1fbc0ad0197faf2da9a5849eec2164528c976491f290d70a48c3d1896da3d7`.
  Frontend index SHA-256:
  `4adb389a296431055039686c9dbdb8c9be8f656f7f7170fa99613d64413dbf2e`.

## Uniform encounter classification badges

Manual participants use the same 32px classification badge height as creatures
with a reference button. Review covered all 40 before/after pairs per platform,
including the resulting shifts in the participant pane and dialog backdrop.
The interaction and exact comparison assertions are unchanged.

- macOS 27.2 (26B123), arm64, Playwright 1.62.1, source
  `c9c03297eb842d132a60171af15381d0ad3c01ca`. All 12 capture scenarios and
  all 12 ordinary comparison scenarios passed.
- Ubuntu 24.04 x64, Playwright 1.62.1,
  [capture 41967751714](https://github.com/e-kosten/pf2e-atlas/actions/runs/41967751714).
  All 12 capture scenarios passed against CI run 41966825893's authenticated
  fixture, synthetic merge `e7c2ef3721f0ce8a5c342c506c45f58bf5ebdff0`.
  Fixture binary SHA-256:
  `eb9bd4cbe0c8d5505b8e8fd9d39ab059b45135c435f1935044505628b5770c29`.
  Frontend index SHA-256:
  `a7223eeeca0fc5ea53d21595590a526cea08347f8afafe3ccc21c11d1bb5d4a8`.

## Inline encounter editing

Source `593d1d4889e8314a3428240ac027d7b7311f6790`, Playwright 1.62.1.
The pending and settled Drained previews and Quickened editor show the blank
initiative dash and quieter name and HP values in the updated encounter layout.
Three desktop Chromium references changed per OS.

- macOS 27.2 (26B123), arm64, used the checkout's browser fixture. All 12
  condition-refinement scenarios passed with ordinary comparisons.
- Linux x64, Ubuntu 24.04, used [capture 41953006156](https://github.com/e-kosten/pf2e-atlas/actions/runs/41953006156)
  and the authenticated fixture from CI run 41952315483, merge commit
  `db2594ca3afe4d67c808acbde69f0c12b81f4319`, which has the same source tree.
  Fixture SHA-256 `0221de0a1945bc763ba09522516dfe2620dfccb4ea6843f93053776ac1056804`.

## Quieter initiative drafting

The pending and settled condition previews and Quickened restriction editor
show the quieter encounter behind their dialogs. The old initiative banner is
gone; the dialogs keep their controls and move with the encounter layout where
applicable. The 12 before/after pairs per platform were reviewed across all four
projects. Exact comparisons and interaction assertions are unchanged.

- macOS 27.2 (26B123), arm64, Playwright 1.62.1: capture based on PR head
  `ef336b8c01716e08d47b8813286eb3773a2c242f`. All eight focused capture
  scenarios passed.
- Ubuntu 24.04 x64, Playwright 1.62.1:
  [capture 41948042147](https://github.com/e-kosten/pf2e-atlas/actions/runs/41948042147)
  passed all eight focused scenarios using the authenticated fixture from CI run
  41943048401, merge commit `72fac4dd10eb2e419426838701400df1d0fa4f18`.
  Fixture binary SHA-256:
  `a9ff1fed78746d9a403ec2543d709a4b48f10176fb4b5cf80ee6ce67dab94757`.

## Consistent encounter empty notes

Source `c68a3d4dcb0b273ac7673e12db79f3d2ffcdd66a`, macOS 27.2 (26B123),
arm64, Playwright 1.62.1. The user approved applying the existing Conditions
empty-note presentation to Trackers: compact muted text with zero paragraph
margins. Thirty-seven macOS frames reflect that line and resulting scroll shifts.
The three unchanged desktop frames remain intact, including two preview frames
whose only capture differences were incidental 1–2 RGB levels.

All 12 capture scenarios and all 12 ordinary comparison scenarios passed across
the four projects. Desktop comparisons passed again after restoring the unchanged
preview references. Parent review covered desktop/tablet; independent Astra review
covered all phone before/after pairs and full-size condition, recovery and turn
states. Existing geometry and comparison tolerances remain unchanged.

Capture used a disposable source checkout and the authenticated candidate fixture,
separately from the ordinary full validation run. Binary SHA-256:
`d0266a5da0498121922a2885c2becf04cdb0454fd70d982553b397511532094f`.
Frontend index SHA-256:
`22c05204479ca0fa01c9eeaacdb27f2a11fc6a9b9157bae7f75f4c2f59952f0e`.
Linux x64, Ubuntu 24.04, Playwright 1.62.1:
[capture 41271088784](https://github.com/e-kosten/pf2e-atlas/actions/runs/41271088784)
passed all 12 scenarios against CI 41270849491's authenticated fixture, PR head
`49b92494e2e28cc80bc75a91d9cba356b86e468d`, synthetic merge
`c043d97c14c75d46b72be2aacbdc6e3f42cec917`. Binary SHA-256:
`af13e4227f5cec001c3cca0fd22b464a7636ae034ea7db84f03cdfe80d864730`;
frontend index SHA-256:
`22c05204479ca0fa01c9eeaacdb27f2a11fc6a9b9157bae7f75f4c2f59952f0e`.
All 40 Linux before/candidate pairs were reviewed: parent desktop/tablet and
independent Astra phones, with capture manifest and image hashes authenticated.
Changes add Trackers and the accepted compact empty note, with corresponding
phone scroll shifts. Condition dialogs, recovery anchors/results and turn actions
remain intact. Ordinary hosted comparisons on the published reference-update head
remain required; capture alone is not comparison evidence. Review evidence is in
`scratch/pr182-linux/` during PR review.

## Manual encounter trackers

macOS 27.2 (26B123), arm64, Playwright 1.62.1, application source
`748d7646`: all 12 capture scenarios passed across the four projects. The new
Trackers section appears below conditions, including behind open condition and
turn dialogs. Review covers all 40 before/after frames; existing modal controls,
condition facts and recovery anchors remain intact. Exact comparisons and geometry
assertions remain enabled. Ordinary comparison results and Linux provenance follow
the captured references; capture alone is not passing comparison evidence.

Ordinary isolated validation at `c6f886b5` passed all 40 affected encounter scenarios
on desktop Chromium and phone WebKit, plus all six condition-refinement scenarios
on phone Chromium and tablet WebKit. Snapshot updates were disabled. Linux
capture/review and hosted comparison remain pending publication.

## Stable modal placement

The shared modal geometry and short-work-area fixes use application source
`7079e31f1a74dddc544ea1d9adf166086cb32677` ([PR #180](https://github.com/e-kosten/pf2e-atlas/pull/180)). Review covers the six modal
checkpoints per project: precedence editor, damage entry/applied, pending/settled
preview, and Quickened restrictions. The selected condition remains readable on
short WebKit screens; recovery retains its anchor when background content shrinks.
Exact-pixel comparisons and the existing one-pixel geometry assertions remain
unchanged.

- macOS 27.2 (26B123), arm64, Playwright 1.62.1: all 12 capture scenarios and 24 ordinary
  condition/layout scenarios passed across the four projects, with snapshot updates
  disabled for the ordinary run. All 40 references were reviewed. The 24 modal
  frames reflect the accepted placement; the 16 document/recovery frames also
  reconcile repeatable platform-specific glyph metrics in existing HP and section
  labels. The cause of those typography differences is unconfirmed; they are not
  attributed to the modal design. Facts, states, wrapping, rows and recovery anchors
  are unchanged. Desktop/tablet source review and independent Astra phone review
  accepted this separate platform reconciliation.
- Linux x64, Ubuntu 24.04, Playwright 1.62.1:
  [capture 41252567238](https://github.com/e-kosten/pf2e-atlas/actions/runs/41252567238)
  passed all 12 scenarios using
  [CI 41252245921](https://github.com/e-kosten/pf2e-atlas/actions/runs/41252245921)'s
  authenticated fixture at synthetic merge
  `52f18815c88d4ae8ce1574565879b2f191fec75d` (PR head 7079e31f).
  Independent desktop/tablet screenshot review and Astra phone review accepted the 24
  modal frames. All 16 nonmodal references remain byte-for-byte unchanged; an
  incidental five-pixel phone Chromium focus-edge difference was excluded.
  Binary SHA-256:
  `043ddde3cb562380ccdcc2887c96b19578a48fb69ebd83e182813c999efcad1f`.
  Frontend index SHA-256:
  `84f2d792177d578f574b99d45d22ea2ea8cfde9917a699d4fcdb8d1eb86406af`.

The local full frontend gate passed 167 files / 1,748 tests, and six repeated WebKit
recovery cases passed without changing their anchor tolerance. Capture is separate
from normal hosted comparison; final-head CI must compare the adopted references
with snapshot updates disabled. These are emulated browser and screenshot checks,
not physical software-keyboard or screen-reader-audio evidence.

## Inline participant name editing

All 40 frames per platform include the readable filled button for directly editing
participant names, with the corresponding text inset and settings placement.
Parent review covered desktop/tablet pairs; independent Astra review covered both
phone projects on each platform. Condition/HP overlays, controls, focus states and
layout geometry remain intact. A few Chromium frames also contain isolated edge
rasterization changes of 1–4 RGB levels. Exact-pixel assertions remain enabled.

- macOS arm64, Playwright 1.62.1, source
  `1dbf14465e712757788694e9765c71da98639681`: all 12 capture scenarios passed,
  followed by all 24 condition/name scenarios across the four projects with
  snapshot updates disabled.
- Linux x64, Ubuntu 24.04, Playwright 1.62.1:
  [capture 41150807438](https://github.com/e-kosten/pf2e-atlas/actions/runs/41150807438)
  passed all 12 scenarios using
  [CI 41149672113](https://github.com/e-kosten/pf2e-atlas/actions/runs/41149672113)'s
  authenticated fixture at merge commit
  `4983110a93a80742c4428290967c43cf9b41b9b5` (PR head `1dbf1446`).
  Binary SHA-256:
  `f1d5512513e00f3d41f734e8adde5c5164227efb3cb269488fb668239e6fc35b`.
  Ordinary hosted comparisons must pass against these reviewed references.

## Condition correction recovery and damage references

macOS arm64, Playwright 1.62.1, source
`f777261b2b8c4da9e7e3ba7e7007961b2dc60202`: four focused capture cases pass,
followed by an ordinary 68-case condition/form/reminder run with snapshot updates
disabled. Twelve frames change: `turn-damage`, `recovery-before` and
`recovery-cleared-anchor` in each maintained project. The damage checkpoint shows
Damage taken and its After IWR explanation. Recovery places Roll/Clear together,
wraps the action group within narrow viewports, and uses native centered top
placement so result growth preserves the popup's side of the anchor. Existing
position/input geometry tolerances remain unchanged; new assertions require both
actions fully in the viewport and the same popup side before/after resolution.
Parent and independent Astra reviewed the changed frames; independent follow-up
review accepted all eight final recovery frames after the phone Chromium side
flip was repaired. The other 28 macOS references remain intact. This is automated
browser/device emulation plus screenshot review, separate from the human's
accepted full-corpus functional preview.

Linux x64, Ubuntu 24.04, Playwright 1.62.1:
[capture 40758969195](https://github.com/e-kosten/pf2e-atlas/actions/runs/40758969195)
passed desktop/phone Chromium and tablet WebKit; phone WebKit stopped at the
pre-existing post-editor passive Edit-tooltip checkpoint before recovery.
[Phone WebKit capture 40759493166](https://github.com/e-kosten/pf2e-atlas/actions/runs/40759493166)
then passed all three repetitions on the same unmodified source and fixture.
These captures use CI40758209873's authenticated synthetic merge
`1c9d41add479bac11fde929c21c6a4e535c2a36a`, whose tree
`2a02f9bb6e2906270d0bdbcf4a7822039571804c` matches reviewed source `f777261b`.
Binary SHA-256:
`a2416969c74f8686959fad5106d340e911e60f6a3c3b72d423204923181ee3a8`;
frontend index SHA-256:
`5d9697feac8b4435c633ac20eeadc781eaff8bae5b926d9bb9770921e6204bdf`.
Parent and independent Astra reviewed the twelve changed Linux frames across all
four projects. Actions remain visible, damage guidance is readable and recovery
stays above its anchor. The existing phone WebKit page-scroll adjustment remains.
The other 28 Linux references stay intact, including incidental phone Chromium
fallback raster differences excluded from adoption. Ordinary final-head CI with
snapshot updates disabled remains required; capture is separate evidence.

The follow-up device harness gives the long precedence/recovery scenario its own
90-second budget, including cold browser setup; individual assertion timeouts and
pixel/geometry thresholds remain unchanged. An API-request-owned encounter fixture
performs bounded, asserted cleanup after page teardown. A cancellation probe
recorded DELETE200 after an intentional timeout and a successful following run
with the same encounter name.

The post-edit document checkpoint now deliberately focuses the updated 1d12
condition-name link and dismisses passive hints. This defines the screenshot state;
it does not certify automatic modal focus restoration. Four macOS
`precedence-sources` frames change only their focus cues. Parent and independent
Astra reviewed every pair; other frames retain their preceding references,
including excluded incidental 1/255 raster changes. All four capture cases and the subsequent twelve ordinary repetitions pass with
snapshot updates disabled. The product source remains `f777261b`; this follow-up changes the test harness and
reference focus state only.

Linux x64, Ubuntu 24.04, Playwright 1.62.1:
[capture 40767178596](https://github.com/e-kosten/pf2e-atlas/actions/runs/40767178596)
passed all four cases using CI40766561296's authenticated fixture. Synthetic merge
`50a9981d41ea930fda537ba5a5c2130057b96e2d` combines test-only main `ce3f6442`
and harness source `e958db26`. Its tree `c8fe5b15b80b276c8f4f3ebc0d4d47f48e8741af`
matches the explicit integration `72abb4a9`. Binary SHA-256:
`90e97ce64f185b5985928b9315b919a06a1c75e128bd06c4f04933eb539f5a4f`;
frontend index SHA-256:
`5a3c68c619e99e7363b10befa4bb40d846ccac72e734c33b07e2aa74ce31eaed`.
The integrated upstream checkpoint dismisses each passive tooltip layer before
comparison. Parent and independent Astra reviewed all four Linux source-focus
pairs: only the intended outline moves to the condition-name link, with no
layout, scroll or clipping changes. Only those four frames are adopted; the
other 36 references remain intact. The incidental phone Chromium fallback
edge-raster differences are excluded. Ordinary final-head CI remains required.

## Encounter settings and participant title alignment

macOS arm64, Playwright 1.62.1, product source
`97075725` (including UI commit `0070fcbf`): all 12 condition-refinement capture
cases pass. The 40 macOS references show the compact encounter cog, participant
settings cog and optically aligned title/classification. Parent reviewed desktop
diffs; independent Astra reviewed before/after pairs across all four projects and
two additional phone frames. Modal bounds, wrapped choices, recovery anchors and
source-list geometry remain stable. Sparse glyph-edge raster differences outside
the headers do not move controls or change content. The Linux references below
come from a separate Ubuntu capture; macOS pixels are not reused for Linux.
Ordinary comparison with updates disabled passes the 187 other device cases;
all four life-status cases pass after updating their participant menu interaction.

Linux x64, Ubuntu 24.04, Playwright 1.62.1:
[capture 40717852651](https://github.com/e-kosten/pf2e-atlas/actions/runs/40717852651)
passed all 12 focused interaction/geometry cases using CI40717173268's fixture.
The fixture source is merge `acc5cb5a74fa19f0d19c603e494e1a9bee65a4e5`, with parents
main `bb80d85f` and reviewed PR140 head `0f48210e`. Binary SHA-256:
`5ebf6522dd13fcc45ba380ca0d7dcacea26dbab6873ac6b6f115eed835b61658`;
frontend index SHA-256:
`e404bd492ce271195a7ae2dcf5ad9a085c09ab61b5868e958173e774f02d0b2b`.
All 40 Linux images retain their original dimensions; parent pixel review found
meaningful differences confined to the changed heading regions. Independent
Astra review compared one before/after pair per project and four additional
phone/tablet frames. Modal bounds, wrapping, recovery anchors, source-list spacing
and focus outlines remain stable. Ordinary CI comparison keeps updates disabled
and exact pixel tolerance zero.

## Intrinsic dice-popover recovery references

PR128's shared intrinsic sizing changes the recovery popover width and content
inset while retaining its right edge, arrow and controls. The eight Linux
`recovery-before` and `recovery-cleared-anchor` frames were reviewed by the parent
and independent Astra across all four projects. Other Linux references remain
unchanged; two incidental phone Chromium raster differences from capture were
excluded. Exact pixel tolerance remains zero.

Linux x64, Ubuntu 24.04, Playwright 1.62.1:
[capture 40457056559](https://github.com/e-kosten/pf2e-atlas/actions/runs/40457056559)
passed all four focused interaction/geometry cases using CI40453942587's fixture.
Its synthetic merge `51c342dc9b8889a1700bf2d63bc180a9d3fe8a7d` has the same tree
`ce5dd89d11d50e2f30020a025101bcfbc429449e` as reviewed PR head
`206b9829a26057ec3f0fa0833b7f86a3af00d750`. Binary SHA-256:
`9a5e8f8fd9a8453ca0256866e1ffac634b3325f4c3f88331607a1811b2eacb1c`;
frontend index SHA-256:
`1875c1ee930bffdd15c1365cbe5b3047916d023b0691e6e2bb9f472dccc562e2`.
All four before frames match the failing ordinary CI actuals byte-for-byte.
The existing macOS references are preserved; these Linux images were captured
separately. Ordinary hosted comparison with updates disabled remains required.

## Early reaction controls

macOS arm64, Playwright 1.62.1, source
`c68cf7795b191ab4fbec498ade4ef026f87aed0c`: all 12 condition-refinement cases
pass with snapshot updates disabled after adopting 24 reviewed frames. Six frames
per project now include the pre-turn `Reaction [Allow]` control and consequent
condition-list positions. Parent review covers desktop Chromium and tablet WebKit;
independent Astra review covers both phone projects. Phone WebKit also has small
viewport/modal-position shifts, with field layout, focus and reachable controls
preserved. Unrelated tiny border differences in three turn-damage frames were
discarded; those original references pass the ordinary comparison run.

Linux x64, Ubuntu 24.04, Playwright 1.62.1:
[capture 40421151327](https://github.com/e-kosten/pf2e-atlas/actions/runs/40421151327)
passes all 12 cases against CI 40420614895's fixture, synthetic merge
`fa90cff879538b4bc355e4c8c892f454309a86fd`. Its tree matches source `c68cf779`
(`33cce1b29310db995d338b81f593d5ffc52f924e`). Parent reviewed desktop/tablet;
independent Astra reviewed both phone projects. Adopted 22 product frames, keeping
two incidental border-only changes out of the update. Phone WebKit wraps Allow
onto a separate row and changes viewport/modal positions while preserving fields,
focus and reachable actions. Ordinary hosted comparison with updates disabled
remains required. Fixture SHA-256:
`2f3165ca4f80d4360a3cf72e6d3339ced123487fff832ad66ea10fab714ed8bf`;
frontend index SHA-256:
`2180e87aef2d9cc541b8f8809c35cf43ba2f28ddd956b4689e6047df3d84e555`.

## Bounded HP editor references

The accepted HP layout reserves space for the numeric facts and action buttons.
Narrow panels keep the action group below the values; long formulas scroll
inside the capped editor. Condition, damage, recovery and modal content remain
intact. Exact pixel comparisons retain `maxDiffPixels: 0`.

macOS arm64, Playwright 1.62.1: source
`15e40d7c1006b258c7da79030733e7abeaa058fb` passes all 12 capture scenarios.
Thirty phone/tablet frames change for the HP action row and consequent content,
anchor and overlay-background positions. Parent review covers ten tablet pairs;
independent Astra review covers twenty phone pairs. The ten desktop references
remain byte-identical to the preceding accepted set.

Linux x64, Ubuntu 24.04, Playwright 1.62.1:
[capture 40263640425](https://github.com/e-kosten/pf2e-atlas/actions/runs/40263640425)
passes all 12 scenarios using CI 40262746889's fixture from synthetic merge
`6f4d7cfc1e798f7b23257f9d3769fa4516e3c880`. Its Git tree is identical to the
macOS source above (`bedd7d6f95d662e55b1a3127dfd976197c491688`). Only ten phone
Chromium frames change, independently reviewed by Astra; the other thirty
references remain byte-identical. Binary SHA-256:
`33265b43b692eb49e67f63837fb9c543c0dd075c15678bd3f3e115f2297842c2`;
frontend index SHA-256:
`cc615bc2b95756fc3fc0d0bc6b58e8e466f92bb52aff0959c74ac2abf366c6ba`.
These are separate platform captures, not copied across operating systems.

## Product theme references

### Accepted explanation cues

The quiet underline for explainable values replaces the older colored action-count
button. macOS arm64 / Playwright 1.62.1, source `10f1a0ca`, changed only the desktop
Quickened checkpoint. Parent and independent Astra reviewed its before/after/diff;
modal content, controls and geometry remain unchanged. The ordinary 135-case run
passed 134 cases, with only this expected reference difference; after adoption the
four-project focused Quickened run passes with snapshot updates disabled.

Linux x64 / Ubuntu 24.04 / Playwright 1.62.1:
[capture 40269847894](https://github.com/e-kosten/pf2e-atlas/actions/runs/40269847894)
passed all four focused Quickened cases using CI run 40269510944's artifact,
reviewed PR head `10f1a0cace07e48620a617058e724adb42f0f576` and synthetic merge
`928ea1819005b4975b001965c838a4e1b1fce4e0`. Binary SHA-256:
`5cd9752c8bce67d7e0a13eaa632b60b00ce54911f91b9709a49f95751d142d36`;
frontend index SHA-256:
`8ab47ebdca147f5af044daa303bca5fbc1679f9372dc8ea6decdab5f48fba420`.
Only desktop Chromium and phone Chromium Quickened PNGs changed. Parent and
independent Astra authenticated hashes and reviewed both pairs: desktop shows the
accepted cue plus a one-pixel dimmed-background alignment change; phone has 146
changed background pixels and none inside the modal. Phone/tablet WebKit remain
byte-identical. Pair evidence and hashes are in
`scratch/pr-heightening-review/linux-capture-40269847894`.
Ordinary hosted comparison with snapshot updates disabled remains required.

Current-main integration `318258e8` retains the newer HP workflow references below.
[Linux capture 40271798183](https://github.com/e-kosten/pf2e-atlas/actions/runs/40271798183)
passed four focused Quickened cases against CI40271508269's authenticated fixture,
synthetic merge `c318559a8d14d95b3f8970e929776c6c3a623ad0` (parents `d22a68f3`
and `318258e8`). Binary SHA-256:
`da64a3a8c388c696b6613f131bf988876a083c445878f1ef80ce2cda9f9848da`;
index SHA-256: `656fa09e98695af8d78492e3adda772978a75d41bcb12e825c2004fc410d8033`.
Parent and independent Astra authenticated all 40 pairs. Only phone Chromium
Quickened changes: 113 dimmed-background pixels, none inside the modal. Its current
SHA-256 is `e807aee4550e94786fc7d5721feab617958622a38fb9cce834e53c60afe951fb`.
This resolves the overlapping HP/underline reference; all other imported references
remain intact. Combined macOS ordinary matrix passes all 143 cases. Evidence:
`scratch/pr-heightening-review/linux-integration-40271798183`.

### Accepted encounter workflow references

macOS arm64, Playwright 1.62.1: source `5ddfb9be795d8d1784b48675d7ac2c3582685083`
captures the accepted compact roster header, state/turn placement, persistent
Add/initiative footer and aligned pane insets. All 12 capture scenarios pass their
interaction/geometry assertions. All 40 changed before/candidate frames were
reviewed: parent reviewed desktop/tablet pairs, independent Astra reviewed both
phone projects and authenticated their hashes. Foreground condition/edit/recovery
content and controls remain intact. Pair evidence and hashes are retained in
`scratch/pr109-review/reference-pairs/`; the source-default match fix also has a
separate blocked-write browser check. An ordinary comparison run remains required.

Linux x64, Ubuntu 24.04, Playwright 1.62.1:
[capture 40252941816](https://github.com/e-kosten/pf2e-atlas/actions/runs/40252941816)
passed all 12 scenarios using CI run 40252568623's authenticated fixture, PR head
`5ddfb9be795d8d1784b48675d7ac2c3582685083` and synthetic merge
`23e455f1de7f16a9ead21067ff6a3823d1bebee8`. Binary SHA-256:
`52dbf01081eb7977cec02993d9c877bc4bd8e51332a177c9ec573733bb578c34`;
frontend index SHA-256:
`7d87de6ef83fcf9ffadb62d01422f89c165fe819cb83b315cdac1ec812708964`.
All 40 Linux pairs were separately reviewed by the parent (desktop/tablet) and
independent Astra (phones), with hashes authenticated before adoption. Ordinary
hosted comparison remains required; macOS PNGs were not copied to Linux.

The current references capture the accepted Ink dark neutral ramp, bright dark
text family and stronger overlay/control contrast while retaining the
parchment-and-oxblood light theme. All four projects passed their 12 interaction
and geometry scenarios during both captures. Review of every changed frame found
no layout, content, focus-target or overlay-anchor changes: 27 macOS and 33 Linux
frames changed, while the remaining 20 frames are byte-identical to the preceding
product-theme references. Parent review covered all before/candidate contact
sheets; independent presentation review covered all four projects on both
platforms.

macOS arm64, Playwright 1.62.1: captured locally from PR head
`e1874061a458a9471a4282367f307697b55c6625` using all four maintained projects.

Linux x64, Ubuntu 24.04, Playwright 1.62.1:
[capture 40248877625](https://github.com/e-kosten/pf2e-atlas/actions/runs/40248877625)
passed all 12 scenarios using the authenticated fixture from CI 40239066738,
PR head `e1874061a458a9471a4282367f307697b55c6625` and synthetic merge commit
`00082a026c4f02230be5b952969201794581a0dc`. Binary SHA-256:
`e31d99d8ee1f065ad8918d4f42a64b73c5e86b8c0d677c3b9c5ecdbb4e2511f4`;
frontend index SHA-256:
`bf677e939007b4ceda2492f419bebc6809ed6a8fbe899affe30e3f9c4d4e52e2`.
An ordinary hosted comparison with snapshot updates disabled remains the final
acceptance check for the published candidate.

### Pre-Ink product-theme baseline

The preceding references captured the accepted parchment-and-oxblood light theme,
oxblood-and-brass dark theme, workbench layout and revised record identity. The
live product direction was accepted before capture. All 80 macOS/Linux frames
were then reviewed in per-project contact sheets, with the editor, preview,
Quickened, damage and recovery states also inspected at full size. Exact pixel
comparison remains enabled.

macOS arm64, Playwright 1.62.1: captured from source
`3d643cae21f511f9f4c9aef1e055d9a9c5636d09` using all four maintained projects.
All 12 interaction and geometry scenarios passed while generating the 40 frames.
The same candidate also passed the four-project spell-rank keyboard journey.

Linux x64, Ubuntu 24.04, Playwright 1.62.1: [capture 40170724383](https://github.com/e-kosten/pf2e-atlas/actions/runs/40170724383)
passed all 12 scenarios using the authenticated fixture from CI 40169761259,
PR head `7f212c71e527b95feca31b54dfce7cbf161ae6d0` and synthetic merge commit
`4b4edde5f9bf37934c713dda40e0f3fd4a209621`. Binary SHA-256:
`17ee086c535451354e52a3929d6e319f8d14b309f3f3c4b9f403dd1c85449b6d`;
frontend index SHA-256:
`f85d47e55d28e663f69b14cdd93efdaaac59e4ead384bc71f26b1be779bffdef`.
The later keyboard-focus and production chunk-initialization repairs do not alter
these frames. A normal hosted comparison with snapshot updates disabled remains
the final acceptance check for the published candidate.

## Final creature/encounter validation references

The current references use the human-accepted creature/encounter direction plus
reviewed recovery focus and plain Actions-label refinements. An unmodified
three-action allowance has no explanation control; modified/uncertain allowances
keep their calculation without duplicate spending fields or current-turn captions.
Passive hints are deliberately dismissed before the source/fallback checkpoints.
Exact pixel comparison remains enabled.

macOS arm64, Playwright 1.62.1: captured on source
`ae5d763f1ca4ba9396e54612e1c7a26b478b3faa` using the four maintained projects.
All 12 capture scenarios and the subsequent ordinary 12-scenario/40-frame comparison
pass. Thirteen frames change from the preceding `0af3421d` set: parent directly
reviewed nine desktop/tablet pairs, independent Astra reviewed four phone pairs;
27 frames remain byte-identical to their previous reviewed references. Review
hashes and pair evidence are under `scratch/review/creature-final-visuals/r24`
and `scratch/review/creature-final-astra/r24-final-mac-phone-hashes.json`.

Linux x64, Ubuntu 24.04, Playwright 1.62.1: [capture 40142986865](https://github.com/e-kosten/pf2e-atlas/actions/runs/40142986865)
passed all 12 scenarios using the authenticated fixture from CI 40142708941,
merge commit `3137c52698ea14989b10dd955ec81c10f02afdd7` (tree identical to the
source head above). Binary SHA-256:
`9d70295cbf9983bad2a6d0be3b0ead2fa59aa4410f6f828857a9b7fc77817c5d`;
frontend index SHA-256:
`77a45203124dffbb6637e5f49a0ef219ca0d339a8cbd5a94f13142502801f942`.
Parent reviewed ten changed desktop/tablet pairs; ten other desktop/tablet frames
are byte-identical to the independently retained 751366ab capture review.
Independent Astra reviewed twelve phone pairs, including all four previously
excluded source/fallback frames; eight other phone frames reuse verified hashes
from the prior 751366ab approval. All 40 final Linux references are reviewed.
Candidate hashes
and evidence are under `scratch/review/creature-final-visuals/r24/linux` and
`scratch/review/creature-final-astra`.

The later Stunned rules link does not appear in these 40 checkpoint states. It has
separate actual Chromium/WebKit navigation, native-link and focus-return review;
final CI must compare its candidate against these references without updates.
The 16-case recovery matrix also checks keyboard Enter, result focus, innermost
Escape, canonical HP/receipts, base-action visibility and unchanged 1px anchor
tolerances on all four projects. These are browser/device emulation, not physical
device certification. Capture/review and ordinary comparison are separate evidence.

## Initial creature/encounter reference provenance

The macOS set captures the human-accepted r19 direction with the independently
reviewed shared Trait header repair and condition Edit-tooltip touch fix. Source
candidate: `7e7b1b5a945de0f104a1a42c2807ce1cc3601a51`, Playwright 1.62.1 on macOS
arm64, using the four maintained projects and isolated browser fixture. All 12
capture scenarios passed their interaction and geometry assertions. The damage
checkpoint waits for the authoritative Total and enabled Apply action, rather
than accepting an incidental updating state.

All 40 before/candidate pairs were viewed before adoption: parent reviewed the
20 desktop/tablet pairs; independent Astra reviewed the 20 phone pairs. Changes
preserve condition precedence, damage facts and source-removal fallback while
showing the accepted runtime lane, manual resource chips and contextual damage/
recovery rows. Editors no longer leave the initiating Edit tooltip above their
controls. Retained results and settled totals remain visible. Prior references
were preserved under `scratch/review/creature-final-visuals/before`; review details
and candidate hashes are under `scratch/review/creature-final-astra` and
`scratch/review/creature-final-visuals`. Capture does not establish a normal
comparison pass; the full four-project suite must compare these references with
snapshot updates disabled. Linux references are reconciled separately from the
authenticated hosted fixture; macOS PNGs must not be copied to Linux.

## Accepted Ant foundations

The current sets include the accepted shared pane spacing (16px rather than
14px) and persistent neutral cue on editable HP values. They preserve condition
facts, modal interiors, recovery controls and turn-reminder behavior. Each changed
frame was compared with its preserved reference before adoption; screenshot
creation alone does not establish acceptance. Exact `maxDiffPixels: 0` comparisons
remain enabled.

- macOS: 32 frames captured on `1d92e149` with Playwright 1.62.1, macOS arm64;
  eight remain byte-identical to the initial references below. Parent review
  covered 20 desktop/tablet pairs, independent Astra review covered 12 phone pairs.
  Two phone Chromium frames differ only by 21 and 3 pixels at one RGB level;
  their state and geometry are unchanged.
- Linux: 30 frames from [focused run 40017234470](https://github.com/e-kosten/pf2e-atlas/actions/runs/40017234470);
  ten remain byte-identical to the initial Linux references. Parent review covered
  20 desktop/tablet pairs; independent Astra review covered ten phone pairs.
  The authenticated fixture came from CI run 40008176093, merge commit
  `60c77188eab2fcfda71aa18d319af219e6d3d266` (PR head `e57e54e3`), with binary
  SHA-256 `fa517425268c7df0a9488f2a0828c7963eae38adbe9efbccf0b3ffc88a6104a1`
  and frontend index SHA-256
  `5ece17c1221895611c6cb27d52e158834aed132137dfbc1cc1ae6c01cd9f7b6c`.

Both captures passed their 12 interaction scenarios. Ordinary device runs must
subsequently compare the reviewed references without snapshot update. This
reference update does not accept a creature or encounter redesign.

## Initial macOS (darwin) provenance

The initial 40 files preserved the condition-system review evidence, copied byte-for-byte
from the retained implementation worktree's
`scratch/condition-system/refinement/visual`. The original 36 were captured at
09952c71f90ce9cf97a772512fee70371c4bbfd2; four Quickened references were added at
2374dc1d. All 40 matched the final PR91 candidate
09426bf38e6cb15bfb2667625a06a73a06c7f678, merged as
8ddba4630ac17d36078c7a6c7a2c0e82686e9c48. Playwright 1.62.1 on macOS arm64.

## Initial Linux provenance

The initial 40 references were captured and inspected from
[focused run 39901708040](https://github.com/e-kosten/pf2e-atlas/actions/runs/39901708040),
using the authenticated fixture from CI run 39901045751, source merge commit
f7ab2feaca62610b97c76114ec7d1adde8943b93 (PR head e223e9bd).
Ubuntu 24.04 x64, Playwright 1.62.1, the four projects in
`playwright.devices.config.ts`. The fixture's SHA-256 is
`2029e655226a5d50d84b85222c98dffbf4ce9609d5b11f2cb650035a8ce2eb40`;
its frontend index hash is
`b7f08c3f149f65cc5d7c0d09f1e1de284f5e14c7ec58a242d4560a0884dd76b4`.

Product Rust/frontend source and dependencies match merged PR91 (8ddba463).
System-font metrics and wrapping differ between Linux and macOS; Linux references
preserve the existing Linux rendering and do not replace the macOS references.
Review covered source precedence, removal fallback, retained recovery anchors,
pending/settled previews, Quickened restrictions and turn-reminder states. All 12
capture scenarios passed their interaction/geometry assertions. Capture alone
is not comparison evidence; normal CI must subsequently compare these files.

## Encounter actions menu

PR #340 replaces the encounter header's settings cog with an ellipsis when
the menu gains Copy link. The updated references show that intentional icon
change. The condition editor and recovery interaction assertions remain active.

The Linux references came from [focused capture 43552038781](https://github.com/e-kosten/pf2e-atlas/actions/runs/43552038781),
using CI run 43550048669 and fixture merge commit
c0cc04d0655f04ca434d42352b1f502bf827fb4d on Ubuntu 24.04 x64.
The macOS references were captured from the resolved PR worktree with the
encounter-action guard restored on macOS 27.2 arm64. Both used Playwright 1.65.0
and all four device projects.

## Encounter turn summary

PR #413 removes the draft and running labels from the roster and displays the
round and current participant together once a turn starts. The longer label
wraps in the roster and moves the participant rows below it. Twenty desktop
Chromium and tablet WebKit references per platform incorporate the affected
roster pixels. The condition and recovery surfaces retain their previous
references outside that region. Both phone projects retain their existing PNGs.

The [Linux capture](https://github.com/e-kosten/pf2e-atlas/actions/runs/45278561699)
used the fixture from [PR CI](https://github.com/e-kosten/pf2e-atlas/actions/runs/45275215394),
merge commit e34245c98f23cd4a494c0b6a7964ed08a49c722e on Ubuntu 24.04 x64.
The macOS capture used PR head c52274659 on macOS 27.2.1 arm64. Both used
Playwright 1.65.0. All 40 Linux capture frames matched the revised references
with the suite's regular image comparator and zero permitted differing pixels.

## Playwright 1.66.1

The macOS 27.2.1 arm64 capture used f149901ea with only the Playwright
dependency update. Phone WebKit scrolled 65 pixels farther after applying
the precedence edit and one pixel farther after removing the strongest source.
All overlapping pixels matched the previous sources and fallback references
at those offsets. The edited source link and the Turn section retained their
focus outlines. The other 38 checkpoints retained their references.

The [Linux capture](https://github.com/e-kosten/pf2e-atlas/actions/runs/52427411918)
used the [PR #601 fixture](https://github.com/e-kosten/pf2e-atlas/actions/runs/52426772289)
from merge commit fc1e0f04a on Ubuntu 24.04 x64. Playwright 1.66.1 reproduced
the same phone WebKit scroll offsets. The ten phone Chromium frames changed
around text glyphs, with the same wrapping, controls and dialog positions.
The desktop Chromium and tablet WebKit references still matched.
