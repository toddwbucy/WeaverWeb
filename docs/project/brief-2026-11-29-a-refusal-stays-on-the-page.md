# Brief: a refusal on a setup page stays on the page

From the Planner, 2026-11-29, after the operator's walk of a fresh appliance that morning.

## What happened

On the Adapter page, the adapter's pick was refused while the decoder's pull ran: "the pull mp-... of <repository> at <commit> runs, and one pull runs at a time, so ask again once it ends" (`store/admin.rs`). The browser showed that text alone on a bare page, and the operator pressed Back to return to the page. The operator's words: "when I picked the adapter it sent me to a blackscreen to send me a system message ... that I then had to hit the back button to get back to my page...Im pretty sure that is the reason we made popups so that sort of thing wouldnt happen. that is a behaviour we need to fix."

## What to build

- Every refusal a setup page's write answers is shown on the page the operator stands on, in the design system's notice or dialog, with the page and its fields as they were. That covers the pick, the placement, the directories, Confirm, and any other form posted from the setup pages. No refusal is ever a bare text page.
- Find them all: read each setup route's error answer, htmx and plain form posts both. List them in the report, each with what it answered before and after.
- This refusal in particular says it plainly: the model's download is still running, and the adapter can be picked once it ends. Better still, if the design allows, the page shows the download's progress and enables the pick when it ends. Say which was built.
- A test per route that a refusal answers the page with its notice, not a bare body. Perturbation: answer the bare text again.

## Shape

One child on a new base from `main` as it stands, or on the model stack's base where `main` has not moved. On 2026-11-29 `main` stood at `46cfbd5e` with the model stack (#258) unmerged, so the base is the model stack's base at `15795fa4`.
