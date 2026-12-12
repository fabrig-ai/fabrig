//! temper's style tokens and their names (client/web/look.md), as jig's `jig-client-shell-web` `look.rs`.
use skein_ui::{Style, look::Names};

#[must_use]
pub const fn owner() -> skein_ui::Owner {
    skein_ui::Owner { number: temper_client_domain::owner::Owner::Pages.asker().0 }
}

/// Work milestone cards (client/pages/work.md, 1).
pub const WORK_MILESTONE: Style = Style { owner: owner(), token: 804 };
/// Work milestone cards (client/pages/work.md, 1).
pub const MS_CARD: Style = Style { owner: owner(), token: 805 };
/// Work milestone cards (client/pages/work.md, 1).
pub const MS_FOLD: Style = Style { owner: owner(), token: 806 };
/// Work milestone cards (client/pages/work.md, 1).
pub const MS_LANDED: Style = Style { owner: owner(), token: 807 };
/// Work milestone cards (client/pages/work.md, 1).
pub const MS_CHANGE: Style = Style { owner: owner(), token: 808 };
/// Work milestone cards (client/pages/work.md, 1).
pub const MS_MARK: Style = Style { owner: owner(), token: 809 };
/// A Work card's quiet from-line facts (client/pages/work.md, 1).
pub const WORK_FROM_QUIET: Style = Style { owner: owner(), token: 811 };

/// Where things stand (temper/docs/design/client/pages/home.md, 1.1) and
/// Work's attention (temper/docs/design/client/pages/work.md, 1).
pub const WORK_ATTENTION: Style = Style { owner: owner(), token: 838 };
pub const WORK_ATTENTION_LINE: Style = Style { owner: owner(), token: 839 };

/// Milestone parts (client/pages/milestone.md, 2).
pub const MS_STRIP: Style = Style { owner: owner(), token: 794 };
/// Milestone parts (client/pages/milestone.md, 2).
pub const MS_DONE: Style = Style { owner: owner(), token: 795 };
/// Milestone parts (client/pages/milestone.md, 2).
pub const MS_LIVE: Style = Style { owner: owner(), token: 796 };
/// Milestone parts (client/pages/milestone.md, 2).
pub const MS_NEEDS: Style = Style { owner: owner(), token: 797 };
/// Milestone parts (client/pages/milestone.md, 2).
pub const MS_WAITS: Style = Style { owner: owner(), token: 798 };
/// Milestone parts (client/pages/milestone.md, 2).
pub const MS_FAILED: Style = Style { owner: owner(), token: 799 };
/// Milestone parts (client/pages/milestone.md, 2).
pub const MS_TAG: Style = Style { owner: owner(), token: 800 };
/// Home's shared milestone row (client/pages/home.md, 1).
pub const MS_ROW: Style = Style { owner: owner(), token: 801 };
/// A milestone and the goals the filter shows (client/pages/work.md, 1).
pub const GOALS_GROUP: Style = Style { owner: owner(), token: 802 };
/// Goals inset beneath their milestone (client/pages/work.md, 1).
pub const GOALS_GROUP_ROWS: Style = Style { owner: owner(), token: 803 };
/// A milestone's goal row (client/pages/milestone.md, 3).
pub const MS_GOAL: Style = Style { owner: owner(), token: 810 };
/// A milestone in a need's from line (client/pages/needs-you.md, 1).
pub const MS_FROM: Style = Style { owner: owner(), token: 830 };

/// Account rows' quiet lines and moves (client/pages/accounts-words.md, 1).
pub const ACCOUNT_CHECK: Style = Style { owner: owner(), token: 831 };
pub const ACCOUNT_PAYS: Style = Style { owner: owner(), token: 832 };
pub const ACCOUNT_ACTS: Style = Style { owner: owner(), token: 833 };
pub const ACCOUNT_REMOVE: Style = Style { owner: owner(), token: 834 };
pub const ACCOUNT_MOVE: Style = Style { owner: owner(), token: 835 };
pub const ACCOUNT_UP: Style = Style { owner: owner(), token: 836 };
pub const ACCOUNT_DOWN: Style = Style { owner: owner(), token: 837 };
/// Held usage windows (client/pages/accounts-words.md, 1, Usage).
pub const USAGE: Style = Style { owner: owner(), token: 846 };
pub const USAGE_WINDOW: Style = Style { owner: owner(), token: 847 };
pub const USAGE_NAME: Style = Style { owner: owner(), token: 848 };
pub const USAGE_BAR: Style = Style { owner: owner(), token: 849 };
pub const USAGE_USED: Style = Style { owner: owner(), token: 850 };
pub const USAGE_PACE: Style = Style { owner: owner(), token: 851 };
pub const USAGE_FILLS: Style = Style { owner: owner(), token: 852 };
pub const USAGE_WARNED: Style = Style { owner: owner(), token: 853 };
pub const USAGE_LIMITED: Style = Style { owner: owner(), token: 854 };

/// The goal column (client/web/look.md).
pub const GOAL: Style = Style { owner: owner(), token: 377 };
/// The goal heading (client/web/look.md).
pub const GOAL_HEAD: Style = Style { owner: owner(), token: 378 };
/// The goal metadata (client/web/look.md).
pub const GOAL_META: Style = Style { owner: owner(), token: 379 };
/// The goal byline (client/web/look.md).
pub const GOAL_BYLINE: Style = Style { owner: owner(), token: 380 };
/// The goal actions (client/web/look.md).
pub const GOAL_ACTS: Style = Style { owner: owner(), token: 381 };
/// A goal button (client/web/look.md).
pub const GOAL_BTN: Style = Style { owner: owner(), token: 382 };
/// A small goal button (client/web/look.md).
pub const GOAL_SMALL: Style = Style { owner: owner(), token: 383 };
/// A quiet goal button (client/web/look.md).
pub const GOAL_QUIET: Style = Style { owner: owner(), token: 384 };
/// A primary goal button or its recommendation (client/web/look.md).
pub const GOAL_PRIMARY: Style = Style { owner: owner(), token: 385 };
/// The goal needs band (client/web/look.md).
pub const GOAL_BAND: Style = Style { owner: owner(), token: 386 };
/// The goal needs band tag (client/web/look.md).
pub const GOAL_BAND_TAG: Style = Style { owner: owner(), token: 387 };
/// The goal needs choices (client/web/look.md).
pub const GOAL_CHOICES: Style = Style { owner: owner(), token: 388 };
/// The goal report and side columns (client/web/look.md).
pub const GOAL_TWO: Style = Style { owner: owner(), token: 389 };
/// The goal report (client/web/look.md).
pub const GOAL_REPORT: Style = Style { owner: owner(), token: 390 };
/// A goal section title (client/web/look.md).
pub const GOAL_TITLE: Style = Style { owner: owner(), token: 391 };
/// The goal typing indicator (client/web/look.md).
pub const GOAL_TYPING: Style = Style { owner: owner(), token: 392 };
/// The goal side column (client/web/look.md).
pub const GOAL_SIDE: Style = Style { owner: owner(), token: 393 };
/// A goal side section (client/web/look.md).
pub const GOAL_SECTION: Style = Style { owner: owner(), token: 394 };
/// The goal facts (client/web/look.md).
pub const GOAL_FACTS: Style = Style { owner: owner(), token: 395 };
/// A live milestone goal's first wait (client/pages/milestone.md, 3).
pub const GOAL_WAIT: Style = Style { owner: owner(), token: 860 };
/// The goal task progress bar (client/web/look.md).
pub const GOAL_BAR: Style = Style { owner: owner(), token: 396 };
/// A landed goal task segment (client/web/look.md).
pub const GOAL_BAR_LANDED: Style = Style { owner: owner(), token: 397 };
/// A running goal task segment (client/web/look.md).
pub const GOAL_BAR_RUNNING: Style = Style { owner: owner(), token: 398 };
/// A goal task line (client/web/look.md).
pub const GOAL_LINE: Style = Style { owner: owner(), token: 399 };
/// A running goal task line (client/web/look.md).
pub const GOAL_LINE_RUNNING: Style = Style { owner: owner(), token: 400 };
/// A goal task needing the person (client/web/look.md).
pub const GOAL_LINE_NEEDS: Style = Style { owner: owner(), token: 401 };
/// The landed goal tasks fold (client/web/look.md).
pub const GOAL_LANDED_FOLD: Style = Style { owner: owner(), token: 402 };
/// The goal messages (client/web/look.md).
pub const GOAL_SENT: Style = Style { owner: owner(), token: 403 };
/// A message from the person (client/web/look.md).
pub const GOAL_YOU: Style = Style { owner: owner(), token: 404 };
/// The goal composer box (client/web/look.md).
pub const GOAL_COMPOSER_BOX: Style = Style { owner: owner(), token: 405 };
/// The goal composer (client/web/look.md).
pub const GOAL_COMPOSER: Style = Style { owner: owner(), token: 406 };
/// The goal composer hint (client/web/look.md).
pub const GOAL_HINT: Style = Style { owner: owner(), token: 407 };
/// A goal sheet field (client/web/look.md).
pub const GOAL_FIELD: Style = Style { owner: owner(), token: 408 };
/// A goal sheet text input (client/web/look.md).
pub const GOAL_TEXT: Style = Style { owner: owner(), token: 409 };
/// The start goal sheet (client/web/look.md).
pub const SHEET: Style = Style { owner: owner(), token: 410 };
/// The sheet muted words (client/web/look.md).
pub const SHEET_MUTED: Style = Style { owner: owner(), token: 411 };
/// The sheet ways fieldset (client/web/look.md).
pub const SHEET_FIELDSET: Style = Style { owner: owner(), token: 412 };
/// A sheet way option (client/web/look.md).
pub const SHEET_OPTION: Style = Style { owner: owner(), token: 413 };
/// The sheet ways link (client/web/look.md).
pub const SHEET_LINK: Style = Style { owner: owner(), token: 414 };
/// The sheet actions (client/web/look.md).
pub const SHEET_FOOT: Style = Style { owner: owner(), token: 415 };
/// The sheet error (client/web/look.md).
pub const SHEET_ERROR: Style = Style { owner: owner(), token: 416 };

/// The session toast (client/pages/README.md).
pub const TOAST: Style = Style { owner: owner(), token: 300 };
/// Work, client/pages/README.md.
pub const WAIT_ROW: Style = Style { owner: owner(), token: 648 };
pub const WAIT_OVERDUE: Style = Style { owner: owner(), token: 649 };
pub const WORK_PAGE: Style = Style { owner: owner(), token: 650 };
/// Work, client/pages/README.md.
pub const WORK_INTRO: Style = Style { owner: owner(), token: 651 };
/// Work, client/pages/README.md.
pub const WORK_KICKER: Style = Style { owner: owner(), token: 652 };
/// Work, client/pages/README.md.
pub const WORK_HEADLINE: Style = Style { owner: owner(), token: 653 };
/// Work, client/pages/README.md.
pub const WORK_LANDING: Style = Style { owner: owner(), token: 655 };
/// Work, client/pages/README.md.
pub const WORK_FILTERS: Style = Style { owner: owner(), token: 656 };
/// Work, client/pages/README.md.
pub const WORK_CHIP: Style = Style { owner: owner(), token: 657 };
/// Work, client/pages/README.md.
pub const WORK_CURRENT: Style = Style { owner: owner(), token: 658 };
/// Work, client/pages/README.md.
pub const WORK_SECTION: Style = Style { owner: owner(), token: 659 };
/// Work, client/pages/README.md.
pub const WORK_SECTION_HEAD: Style = Style { owner: owner(), token: 660 };
/// Work, client/pages/README.md.
pub const WORK_CARD: Style = Style { owner: owner(), token: 661 };
/// Work, client/pages/README.md.
pub const WORK_FROM: Style = Style { owner: owner(), token: 662 };
/// Work, client/pages/README.md.
pub const WORK_AGENT: Style = Style { owner: owner(), token: 663 };
/// Work, client/pages/README.md.
pub const WORK_CODE: Style = Style { owner: owner(), token: 664 };
/// Work, client/pages/README.md.
pub const WORK_PERSON: Style = Style { owner: owner(), token: 665 };
/// Work, client/pages/README.md.
pub const WORK_QUOTE: Style = Style { owner: owner(), token: 666 };
/// Work, client/pages/README.md.
pub const WORK_BAR: Style = Style { owner: owner(), token: 667 };
/// Work, client/pages/README.md.
pub const WORK_ROWS: Style = Style { owner: owner(), token: 668 };
/// Work, client/pages/README.md.
pub const WORK_ROW: Style = Style { owner: owner(), token: 669 };
/// Work, client/pages/README.md.
pub const WORK_BYLINE: Style = Style { owner: owner(), token: 670 };
/// Work, client/pages/README.md.
pub const WORK_MONO: Style = Style { owner: owner(), token: 671 };
pub const WORK_CHOICES: Style = Style { owner: owner(), token: 672 };
pub const WORK_CHOICE: Style = Style { owner: owner(), token: 673 };
pub const WORK_RECOMMENDED: Style = Style { owner: owner(), token: 674 };
pub const WORK_WAY: Style = Style { owner: owner(), token: 675 };

/// The Goals column (client/pages/README.md).
pub const GOALS: Style = Style { owner: owner(), token: 270 };
/// Goals’ intro (client/pages/README.md).
pub const GOALS_INTRO: Style = Style { owner: owner(), token: 271 };
/// Goals’ project and page name (client/pages/README.md).
pub const GOALS_KICKER: Style = Style { owner: owner(), token: 272 };
/// Goals’ count headline (client/pages/README.md).
pub const GOALS_HEADLINE: Style = Style { owner: owner(), token: 273 };
/// Goals’ ways of working (client/pages/README.md).
pub const GOALS_LEDE: Style = Style { owner: owner(), token: 274 };
/// Goals’ byline (client/pages/README.md).
pub const GOALS_BYLINE: Style = Style { owner: owner(), token: 275 };
/// A Goals section (client/pages/README.md).
pub const GOALS_SECTION: Style = Style { owner: owner(), token: 276 };
/// A Goals section’s heading and actions (client/pages/README.md).
pub const GOALS_SECTION_HEAD: Style = Style { owner: owner(), token: 277 };
/// A Goals section’s title (client/pages/README.md).
pub const GOALS_SECTION_TITLE: Style = Style { owner: owner(), token: 278 };
/// A Goals section’s signal colour (client/pages/README.md).
pub const GOALS_SIGNAL: Style = Style { owner: owner(), token: 279 };
/// An empty Goals list (client/pages/README.md).
pub const GOALS_EMPTY: Style = Style { owner: owner(), token: 280 };
/// Goals’ facts (client/pages/README.md).
pub const GOALS_FACTS: Style = Style { owner: owner(), token: 281 };
/// The Goals rows (client/pages/README.md).
pub const GOALS_ROWS: Style = Style { owner: owner(), token: 282 };
/// A goal’s row link (client/pages/README.md).
pub const GOALS_ROW: Style = Style { owner: owner(), token: 283 };
/// An ended goal’s row (client/pages/README.md).
pub const GOALS_ROW_ENDED: Style = Style { owner: owner(), token: 284 };
/// A goal’s title, counts and state (client/pages/README.md).
pub const GOALS_TOP: Style = Style { owner: owner(), token: 285 };
/// A goal row’s bar, count and state (client/pages/work.md, 1).
pub const GOALS_PROGRESS: Style = Style { owner: owner(), token: 448 };
/// A goal’s report headline (client/pages/README.md).
pub const GOALS_LINE: Style = Style { owner: owner(), token: 286 };
/// Goals’ filter buttons (client/pages/README.md).
pub const GOALS_FILTERS: Style = Style { owner: owner(), token: 287 };
/// The button to read more goals (client/pages/README.md).
pub const GOALS_MORE: Style = Style { owner: owner(), token: 288 };
/// A goal needing the person (client/pages/README.md).
pub const GOALS_STATE_NEEDS: Style = Style { owner: owner(), token: 289 };
/// A running goal (client/pages/README.md).
pub const GOALS_STATE_RUNNING: Style = Style { owner: owner(), token: 290 };
/// A planning goal (client/pages/README.md).
pub const GOALS_STATE_PLANNING: Style = Style { owner: owner(), token: 291 };
/// A goal paused by the person (client/pages/README.md).
pub const GOALS_STATE_PAUSED: Style = Style { owner: owner(), token: 292 };
/// A goal waiting for dependencies or resources (client/pages/work.md, 1).
pub const GOALS_STATE_WAITS: Style = Style { owner: owner(), token: 793 };
/// A landed goal (client/pages/README.md).
pub const GOALS_STATE_LANDED: Style = Style { owner: owner(), token: 293 };
/// A closed or failed goal (client/pages/README.md).
pub const GOALS_STATE_CLOSED: Style = Style { owner: owner(), token: 294 };
/// Changes page parts (temper/docs/design/client/pages/README.md).
pub const CHANGES: Style = Style { owner: owner(), token: 180 };
/// Changes page parts (temper/docs/design/client/pages/README.md).
pub const CHANGES_RED: Style = Style { owner: owner(), token: 184 };

/// The Chats page and its parts (client/pages/README.md).
pub const CHATS_PAGE: Style = Style { owner: owner(), token: 254 };
pub const CHATS_INTRO: Style = Style { owner: owner(), token: 255 };
pub const CHATS_KICKER: Style = Style { owner: owner(), token: 256 };
pub const CHATS_BAND: Style = Style { owner: owner(), token: 258 };
pub const CHATS_TAG: Style = Style { owner: owner(), token: 259 };
pub const CHATS_SECTION: Style = Style { owner: owner(), token: 260 };
pub const CHATS_SECTION_HEAD: Style = Style { owner: owner(), token: 261 };
pub const CHATS_ACT: Style = Style { owner: owner(), token: 262 };
pub const CHATS_MORE: Style = Style { owner: owner(), token: 263 };
pub const CHATS_ROWS: Style = Style { owner: owner(), token: 264 };
pub const CHATS_ROW: Style = Style { owner: owner(), token: 265 };
pub const CHATS_ROW_ENDED: Style = Style { owner: owner(), token: 266 };
pub const CHATS_LINE: Style = Style { owner: owner(), token: 268 };
pub const CHATS_HEAD: Style = Style { owner: owner(), token: 1326 };
pub const CHATS_HEADLINE: Style = Style { owner: owner(), token: 1327 };
pub const CHATS_SIGNAL: Style = Style { owner: owner(), token: 1328 };
pub const CHATS_FACTS: Style = Style { owner: owner(), token: 1329 };
pub const CHATS_FACT: Style = Style { owner: owner(), token: 1330 };
pub const CHATS_NAME: Style = Style { owner: owner(), token: 1331 };
pub const CHATS_INSIDE: Style = Style { owner: owner(), token: 1332 };
pub const CHATS_META: Style = Style { owner: owner(), token: 1333 };
pub const TABBAR_CHATS: Style = Style { owner: owner(), token: 1334 };
pub const STATE_NEEDS: Style = Style { owner: owner(), token: 269 };
/// A session's byline, status, spend and controls (client/pages/README.md).
pub const SESSION_RIGHT: Style = Style { owner: owner(), token: 246 };
/// The rename form in the chat's bar (client/pages/chat/README.md, 1).
pub const CHAT_RENAME: Style = Style { owner: owner(), token: 247 };
/// A chat's scrolling column and working indicator (client/pages/README.md).
pub const THREAD_INNER: Style = Style { owner: owner(), token: 321 };
pub const TYPING: Style = Style { owner: owner(), token: 322 };
pub const TURN_TOOL: Style = Style { owner: owner(), token: 324 };
pub const TOOL_FILE: Style = Style { owner: owner(), token: 325 };
pub const BY_DELEGATE: Style = Style { owner: owner(), token: 323 };
/// A new chat's centred repository context (client/pages/README.md).
pub const META_LINE: Style = Style { owner: owner(), token: 253 };
/// A session’s main. (client/pages/README.md).
pub const SESSION: Style = Style { owner: owner(), token: 234 };
/// The session’s path and runs’ line. (client/pages/README.md).
pub const SESSION_TOP: Style = Style { owner: owner(), token: 235 };
/// The session’s composer form. (client/pages/README.md).
pub const SESSION_FOOT: Style = Style { owner: owner(), token: 236 };
/// The session’s text area and Send. (client/pages/README.md).
pub const SESSION_COMPOSER: Style = Style { owner: owner(), token: 237 };
/// The session’s keyboard hint. (client/pages/README.md).
pub const SESSION_HINT: Style = Style { owner: owner(), token: 238 };
/// The session’s conversation region. (client/pages/README.md).
pub const CONVO: Style = Style { owner: owner(), token: 239 };
/// The session’s Where navigation. (client/pages/README.md).
pub const CRUMBS: Style = Style { owner: owner(), token: 240 };
/// The phone’s link back to Chats or Settings. (client/pages/README.md).
pub const BACK: Style = Style { owner: owner(), token: 241 };
/// The wide page’s path through Home and Chats or Settings. (client/pages/README.md).
pub const TRAIL: Style = Style { owner: owner(), token: 242 };
/// The session’s account and model line. (client/pages/README.md).
pub const BYLINE: Style = Style { owner: owner(), token: 243 };
/// Ask temper’s opening. (client/pages/README.md).
pub const STARTER: Style = Style { owner: owner(), token: 244 };
/// A new chat’s suggested first messages. (client/pages/README.md).
pub const STARTERS: Style = Style { owner: owner(), token: 245 };
/// Ask temper's opening questions (temper/docs/design/client/pages/ask-temper.md, 1).
pub const ASK_CARDS: Style = Style { owner: owner(), token: 1045 };
pub const ASK_EXPLAIN: Style = Style { owner: owner(), token: 1046 };
pub const ASK_CONFIGURE: Style = Style { owner: owner(), token: 1047 };
pub const ASK_ICON: Style = Style { owner: owner(), token: 1048 };
pub const ASK_Q: Style = Style { owner: owner(), token: 1049 };
pub const ASK_D: Style = Style { owner: owner(), token: 1050 };

/// The rail switcher's panel.
pub const PROJECTS_MENU: Style = Style { owner: owner(), token: 190 };
/// The rail switcher's actions.
pub const PROJECTS_ACTS: Style = Style { owner: owner(), token: 191 };
/// The switcher's phone-only links (client/view-navigation.md, 1).
pub const PROJECTS_PHONE: Style = Style { owner: owner(), token: 196 };
/// A switcher row's repository words.
pub const PROJECTS_REPO: Style = Style { owner: owner(), token: 192 };
/// The additional repository count.
pub const PROJECTS_MORE: Style = Style { owner: owner(), token: 193 };
/// A switcher row: the name and its small words.
pub const PROJECTS_ROW: Style = Style { owner: owner(), token: 194 };
/// A repository link in the look of its surrounding words.
pub const REPOSITORY_LINK: Style = Style { owner: owner(), token: 195 };
/// Home's home (client/pages/README.md).
pub const HOME: Style = Style { owner: owner(), token: 200 };
/// Home's intro (client/pages/README.md).
pub const HOME_INTRO: Style = Style { owner: owner(), token: 201 };
/// Home's kicker (client/pages/README.md).
pub const HOME_KICKER: Style = Style { owner: owner(), token: 202 };
/// Home's lede (client/pages/README.md).
pub const HOME_LEDE: Style = Style { owner: owner(), token: 203 };
/// Home's begin (client/pages/README.md).
pub const HOME_BEGIN: Style = Style { owner: owner(), token: 204 };
/// Home's steps (client/pages/README.md).
pub const HOME_STEPS: Style = Style { owner: owner(), token: 205 };
/// Home's step (client/pages/README.md).
pub const HOME_STEP: Style = Style { owner: owner(), token: 206 };
/// Home's acts (client/pages/README.md).
pub const HOME_ACTS: Style = Style { owner: owner(), token: 207 };
/// Home's primary (client/pages/README.md).
pub const HOME_PRIMARY: Style = Style { owner: owner(), token: 208 };
/// Home's quiet (client/pages/README.md).
pub const HOME_QUIET: Style = Style { owner: owner(), token: 209 };
/// Home's done (client/pages/README.md).
pub const HOME_DONE: Style = Style { owner: owner(), token: 213 };
/// Home's Needs you region (client/pages/README.md).
pub const HOME_NEEDS: Style = Style { owner: owner(), token: 214 };
/// A Home section's heading and link (client/pages/README.md).
pub const HOME_HEAD: Style = Style { owner: owner(), token: 215 };
/// Findings counted by severity in Home's head (client/pages/home.md, 1).
pub const HOME_SEVS: Style = Style { owner: owner(), token: 484 };
/// The Needs you heading while something needs the person (client/pages/README.md).
pub const HOME_SIGNAL: Style = Style { owner: owner(), token: 216 };
/// Home's wide-page Answer in a row link (client/pages/README.md).
pub const HOME_IN_A_ROW: Style = Style { owner: owner(), token: 217 };
/// Home's linked needs or chat rows (client/pages/README.md).
pub const HOME_ROWS: Style = Style { owner: owner(), token: 218 };
/// A Home row's kind or state and age (client/pages/README.md).
pub const HOME_WHEN: Style = Style { owner: owner(), token: 219 };
/// A Home section's empty words (client/pages/README.md).
pub const HOME_EMPTY: Style = Style { owner: owner(), token: 220 };
/// Home's Chats region (client/pages/README.md).
pub const HOME_CHATS: Style = Style { owner: owner(), token: 221 };
/// Home's phone question and Answer link (client/pages/README.md).
pub const HOME_CTA: Style = Style { owner: owner(), token: 222 };
/// Home's phone Answer control (client/pages/README.md).
pub const HOME_CTA_GO: Style = Style { owner: owner(), token: 223 };
/// To begin's optional tag (client/pages/README.md).
pub const HOME_TAG: Style = Style { owner: owner(), token: 229 };
/// To begin's Skip button (client/pages/README.md).
pub const HOME_SKIP: Style = Style { owner: owner(), token: 231 };
/// Home’s lede and Accounts link (client/pages/README.md).
pub const HOME_LEDES: Style = Style { owner: owner(), token: 233 };
/// Home’s small repository actions (client/pages/README.md).
pub const HOME_SMALL: Style = Style { owner: owner(), token: 372 };
/// A repository’s progress line (client/pages/README.md).
pub const HOME_COPY: Style = Style { owner: owner(), token: 371 };
/// To begin’s remaining steps note (client/pages/README.md).
pub const HOME_NOTE: Style = Style { owner: owner(), token: 232 };
/// Home's first needs card (client/pages/README.md).
pub const ASK: Style = Style { owner: owner(), token: 224 };
/// The needs card's task link, kind and age (client/pages/README.md).
pub const ASK_META: Style = Style { owner: owner(), token: 225 };
/// The needs card's words (client/pages/README.md).
pub const ASK_QUESTION: Style = Style { owner: owner(), token: 226 };
/// The needs card's actions (client/pages/README.md).
pub const ASK_CHOICES: Style = Style { owner: owner(), token: 227 };
/// A quiet action on the needs card (client/pages/README.md).
pub const ASK_QUIET: Style = Style { owner: owner(), token: 228 };
/// The frame's navigation.
pub const NAVIGATION: Style = Style { owner: owner(), token: 1 };
/// Every page's main.
pub const MAIN: Style = Style { owner: owner(), token: 2 };
/// A chat's cards and departures.
pub const CARD: Style = Style { owner: owner(), token: 3 };
/// Each line of a chat's conversation.
pub const TURN: Style = Style { owner: owner(), token: 4 };
/// The chats' and a chat's composers.
pub const COMPOSER: Style = Style { owner: owner(), token: 5 };
/// The banner's wordmark.
pub const BRAND: Style = Style { owner: owner(), token: 6 };
/// The live link status.
pub const LIVE: Style = Style { owner: owner(), token: 7 };
/// The connecting link status.
pub const CONNECTING: Style = Style { owner: owner(), token: 8 };
/// The offline link status.
pub const OFFLINE: Style = Style { owner: owner(), token: 9 };
/// The link region's behind status.
pub const BEHIND: Style = Style { owner: owner(), token: 10 };
/// A chats section's list.
pub const ROWS: Style = Style { owner: owner(), token: 11 };
/// A chats row.
pub const ROW: Style = Style { owner: owner(), token: 12 };
/// The chats' composer box.
pub const ENTRY: Style = Style { owner: owner(), token: 13 };
/// A chat waiting for the reader.
pub const STATUS_YOURS: Style = Style { owner: owner(), token: 14 };
/// A held chat.
pub const STATUS_HELD: Style = Style { owner: owner(), token: 15 };
/// A retrying chat.
pub const STATUS_RETRYING: Style = Style { owner: owner(), token: 16 };
/// A chat starting or doing work.
pub const STATUS_ACTIVE: Style = Style { owner: owner(), token: 17 };
/// A chat waiting, parked, closing or ended.
pub const STATUS_QUIET: Style = Style { owner: owner(), token: 18 };
/// A chats row's absolute UTC time.
pub const TIME: Style = Style { owner: owner(), token: 19 };
/// The start composer's keyboard hint.
pub const HINT: Style = Style { owner: owner(), token: 20 };
/// The accounts' banner: no usable account, its words and acts.
pub const ACCOUNTS: Style = Style { owner: owner(), token: 22 };
/// The composer's account and model line.
pub const ACCOUNT_LINE: Style = Style { owner: owner(), token: 23 };
/// The agent task page main.
pub const AGENT_PAGE: Style = Style { owner: owner(), token: 24 };
/// The agent task identity and controls.
pub const TASKBAR: Style = Style { owner: owner(), token: 25 };
/// The conversation and its tail.
pub const THREAD: Style = Style { owner: owner(), token: 26 };
/// One message in a conversation turn.
pub const MESSAGE: Style = Style { owner: owner(), token: 27 };
/// A message spoken by a person.
pub const BY_PERSON: Style = Style { owner: owner(), token: 28 };
/// A message spoken by the agent.
pub const BY_AGENT: Style = Style { owner: owner(), token: 29 };
/// A message spoken by a tool.
pub const BY_TOOL: Style = Style { owner: owner(), token: 30 };
/// A message containing instructions.
pub const BY_SYSTEM: Style = Style { owner: owner(), token: 31 };
/// The speaker and message state.
pub const WHO: Style = Style { owner: owner(), token: 32 };
/// The contents of a message.
pub const SAYS: Style = Style { owner: owner(), token: 33 };
/// A tool call or result line.
pub const WORK: Style = Style { owner: owner(), token: 34 };
/// A run or omission marker.
pub const MARKER: Style = Style { owner: owner(), token: 35 };
/// A role's one-line status update in the conversation.
pub const ROLE_STATUS_UPDATE: Style = Style { owner: owner(), token: 1172 };
/// The chat proposal and departure list.
pub const CARDS: Style = Style { owner: owner(), token: 36 };
/// The chat composer and account area.
pub const COMPOSER_AREA: Style = Style { owner: owner(), token: 37 };
/// A list page main.
pub const PAGE: Style = Style { owner: owner(), token: 38 };
/// The page breadcrumb bar.
pub const PAGEBAR: Style = Style { owner: owner(), token: 39 };
/// A section heading row.
pub const HEADING: Style = Style { owner: owner(), token: 40 };
/// The heading row filters.
pub const FILTERS: Style = Style { owner: owner(), token: 41 };
/// The inbox updates list.
pub const UPDATES: Style = Style { owner: owner(), token: 42 };
/// A card kind and path.
pub const META: Style = Style { owner: owner(), token: 43 };
/// A card title.
pub const TITLE: Style = Style { owner: owner(), token: 44 };
/// A card supplied facts.
pub const DETAILS: Style = Style { owner: owner(), token: 45 };
/// An inbox proposal.
pub const KIND_PROPOSAL: Style = Style { owner: owner(), token: 46 };
/// An inbox question.
pub const KIND_QUESTION: Style = Style { owner: owner(), token: 47 };
/// An inbox held task.
pub const KIND_HELD: Style = Style { owner: owner(), token: 48 };
/// An inbox person task.
pub const KIND_PERSON_TASK: Style = Style { owner: owner(), token: 49 };
/// An inbox result.
pub const KIND_RESULT: Style = Style { owner: owner(), token: 50 };
/// An inbox reply.
pub const KIND_REPLY: Style = Style { owner: owner(), token: 51 };
/// The task page header region.
pub const TASK_HEADING: Style = Style { owner: owner(), token: 52 };
/// A task page card region.
pub const TASK_CARD: Style = Style { owner: owner(), token: 53 };
/// The plan tree.
pub const PLAN: Style = Style { owner: owner(), token: 54 };
/// One plan row's own parts.
pub const PLAN_ROW: Style = Style { owner: owner(), token: 55 };
/// The list around a held row card.
pub const PLAN_HOLD: Style = Style { owner: owner(), token: 56 };
/// A done task phase or a settled account outcome.
pub const STATUS_DONE: Style = Style { owner: owner(), token: 58 };
/// The next-run model choice block.
pub const CHOICE: Style = Style { owner: owner(), token: 59 };
/// The accounts page body, separate from the banner notice.
pub const ACCOUNTS_PAGE: Style = Style { owner: owner(), token: 60 };
/// The repository adoption page body.
pub const ADOPTION_PAGE: Style = Style { owner: owner(), token: 61 };
/// A supplied refusal, still announced as a status.
pub const REFUSAL: Style = Style { owner: owner(), token: 63 };
/// A change's steps on its delegation card.
pub const STEPS: Style = Style { owner: owner(), token: 64 };
/// One step on a change's delegation card.
pub const STEP: Style = Style { owner: owner(), token: 65 };
/// A completed step on a change's delegation card.
pub const STEP_DONE: Style = Style { owner: owner(), token: 66 };
/// The playground's project, repository and signed-in role.
pub const CONTEXT: Style = Style { owner: owner(), token: 67 };
/// A plan row's spend.
pub const PLAN_SPEND: Style = Style { owner: owner(), token: 71 };
/// A plan row's dependency line.
pub const DEPENDENCIES: Style = Style { owner: owner(), token: 72 };
/// A task waiting on its dependencies, delegates, an answer or news.
pub const STATUS_WAITING: Style = Style { owner: owner(), token: 73 };
/// An agent task's parent and own identity.
pub const AGENT_LINEAGE: Style = Style { owner: owner(), token: 74 };
/// An agent task's specification, requester and dependencies.
pub const AGENT_BRIEF: Style = Style { owner: owner(), token: 75 };
/// An agent task's current or last run heading.
pub const AGENT_RUN: Style = Style { owner: owner(), token: 76 };
/// An ended agent task's result.
pub const AGENT_RESULT: Style = Style { owner: owner(), token: 77 };
/// What follows an agent task's lines: its outcome, result and plan.
pub const AGENT_FOOT: Style = Style { owner: owner(), token: 81 };
/// The playground context line's repository.
pub const REPOSITORY: Style = Style { owner: owner(), token: 78 };
/// A change's offered acts (client/pages/task.md, 3).
pub const TASK_ACTS: Style = Style { owner: owner(), token: 79 };
/// The agent task composer's steering note (client/pages/task.md, 4).
pub const AGENT_STEER: Style = Style { owner: owner(), token: 80 };
/// The task page's amendment editor (client/pages/task.md, 4).
pub const TASK_AMEND: Style = Style { owner: owner(), token: 82 };
/// A chat's end line (client/pages/README.md).
pub const ENDED: Style = Style { owner: owner(), token: 83 };
/// The day before a chat's turns (client/view.md, 6).
pub const DAY: Style = Style { owner: owner(), token: 84 };
/// A change's card on its task page (client/pages/task.md, 3).
pub const CHANGE: Style = Style { owner: owner(), token: 86 };
/// The tag naming a change in its task page's header (5.10).
pub const CHANGE_TAG: Style = Style { owner: owner(), token: 87 };
/// The step a change is at (5.10).
pub const STEP_CURRENT: Style = Style { owner: owner(), token: 88 };
/// The notice of a held change (5.10).
pub const CHANGE_HOLD: Style = Style { owner: owner(), token: 89 };
/// One of a change's gates, CI's among them (5.10).
pub const GATE: Style = Style { owner: owner(), token: 90 };
/// An ended plan row (5.8).
pub const PLAN_DONE: Style = Style { owner: owner(), token: 91 };
/// The navigation inbox count.
pub const NAV_COUNT: Style = Style { owner: owner(), token: 92 };
/// Labelled facts in a proposal card.
pub const PROPOSAL_FACTS: Style = Style { owner: owner(), token: 93 };
/// An empty list's words, in a dashed box.
pub const EMPTY: Style = Style { owner: owner(), token: 94 };
/// The proposal type above its title.
pub const PROPOSAL_KICKER: Style = Style { owner: owner(), token: 95 };
/// Inbox presentation (client/pages/README.md).
pub const INBOX_TAG: Style = Style { owner: owner(), token: 96 };
/// Inbox presentation (client/pages/README.md).
pub const SUBTLE_COUNT: Style = Style { owner: owner(), token: 97 };
/// Inbox presentation (client/pages/README.md).
pub const KIND_MENU: Style = Style { owner: owner(), token: 98 };
/// Inbox presentation (client/pages/README.md).
pub const WAIT: Style = Style { owner: owner(), token: 99 };
/// Inbox presentation (client/pages/README.md).
pub const UPDATE_TIME: Style = Style { owner: owner(), token: 100 };
/// Centred first-run column.
pub const WELCOME: Style = Style { owner: owner(), token: 101 };
/// Four wizard steps.
pub const WELCOME_STEPS: Style = Style { owner: owner(), token: 102 };
/// One wizard step, marked when current.
pub const WELCOME_STEP: Style = Style { owner: owner(), token: 103 };
/// The playground and setup cards.
pub const WELCOME_CHOICES: Style = Style { owner: owner(), token: 104 };
/// One first-run choice.
pub const WELCOME_CARD: Style = Style { owner: owner(), token: 105 };
pub const WELCOME_STARTING: Style = Style { owner: owner(), token: 1189 };
pub const WELCOME_HELD: Style = Style { owner: owner(), token: 1200 };
/// The step’s introduction.
pub const WELCOME_LEAD: Style = Style { owner: owner(), token: 106 };
/// A choice’s cost and time.
pub const WELCOME_MUTED: Style = Style { owner: owner(), token: 107 };
/// The closing invitation to connect real backends.
pub const WELCOME_AFTER: Style = Style { owner: owner(), token: 108 };
/// Back, Later and the playground alternative.
pub const WELCOME_FOOT: Style = Style { owner: owner(), token: 109 };
/// Shared flow presentation (client/view.md, 2).
pub const FLOW_STEPS: Style = Style { owner: owner(), token: 110 };
/// Shared flow presentation (client/view.md, 2).
pub const FLOW_STEP: Style = Style { owner: owner(), token: 111 };
/// Shared flow presentation (client/view.md, 2).
pub const FLOW_DONE: Style = Style { owner: owner(), token: 112 };
/// Shared flow presentation (client/view.md, 2).
pub const FLOW_CARD: Style = Style { owner: owner(), token: 113 };
/// Shared flow presentation (client/view.md, 2).
pub const FLOW_MUTED: Style = Style { owner: owner(), token: 114 };
/// Shared flow presentation (client/view.md, 2).
pub const FLOW_PROGRESS: Style = Style { owner: owner(), token: 115 };
/// A navigation entry needs the person.
pub const NAV_NEEDS: Style = Style { owner: owner(), token: 116 };
/// A navigation entry is limited.
pub const NAV_LIMITED: Style = Style { owner: owner(), token: 117 };
/// The forge connection flow's main.
pub const CONNECT_FORGE: Style = Style { owner: owner(), token: 118 };
/// A configuration entry or terminal command.
pub const FLOW_CODE: Style = Style { owner: owner(), token: 119 };
/// The Forges page (client/forge/deployment.md).
pub const FORGES: Style = Style { owner: owner(), token: 120 };
/// The setup strip (client/view.md, 1, client/pages/welcome.md, 2).
pub const SETUP_STRIP: Style = Style { owner: owner(), token: 122 };
/// A connection flow's filled primary control.
pub const FLOW_PRIMARY: Style = Style { owner: owner(), token: 125 };
/// A failed line in a connection flow's progress.
pub const FLOW_FAILED: Style = Style { owner: owner(), token: 126 };
/// Organization and repository fields on one responsive row.
pub const FLOW_PAIR: Style = Style { owner: owner(), token: 127 };
/// The opening welcome keeps its introductory heading scale.
pub const WELCOME_INTRO: Style = Style { owner: owner(), token: 128 };
/// The navigation's project label when no project remains.
pub const PROJECT_EMPTY: Style = Style { owner: owner(), token: 129 };
/// A neutral small action.
pub const FLOW_SECONDARY: Style = Style { owner: owner(), token: 130 };
/// A quiet terracotta text link.
pub const FLOW_QUIET: Style = Style { owner: owner(), token: 131 };
/// The forge choices, three across on desktop.
pub const FLOW_CHOICES: Style = Style { owner: owner(), token: 132 };
/// A choice card with bottom-aligned actions.
pub const FLOW_CHOICE: Style = Style { owner: owner(), token: 133 };
/// A stacked choice action group.
pub const FLOW_ACTIONS: Style = Style { owner: owner(), token: 134 };
/// A small muted setup field label.
pub const FLOW_FIELD: Style = Style { owner: owner(), token: 135 };
/// The setup notes as muted bullet points.
pub const FLOW_FACTS: Style = Style { owner: owner(), token: 136 };
/// The model choices, two across on desktop.
pub const MODEL_CHOICES: Style = Style { owner: owner(), token: 137 };
/// A connection details card, separate from Model’s outer Choose card.
pub const FLOW_DETAILS: Style = Style { owner: owner(), token: 138 };
/// The API key card limits its contents to the reference's 420 px maximum.
pub const MODEL_KEY: Style = Style { owner: owner(), token: 139 };
/// The configured admin's first repository group.
pub const ADMIN_FIRST: Style = Style { owner: owner(), token: 140 };
/// The first repository group's legend.
pub const ADMIN_LEGEND: Style = Style { owner: owner(), token: 141 };
/// The Model ending’s definition list, scoped away from Accounts and Forges.
pub const MODEL_FACTS: Style = Style { owner: owner(), token: 142 };
/// The Model ending’s wrapping row of actions.
pub const MODEL_ACTIONS: Style = Style { owner: owner(), token: 143 };
/// A muted repository line tight beneath its setup heading.
pub const FLOW_SUBTITLE: Style = Style { owner: owner(), token: 144 };
/// The muted description of a Model way’s Details.
pub const MODEL_DESCRIPTION: Style = Style { owner: owner(), token: 145 };
/// Native terms and definitions inside the Model ending’s list.
pub const MODEL_FACT: Style = Style { owner: owner(), token: 146 };
/// The Model sign-in’s external address and folded paste.
pub const MODEL_SIGN_IN: Style = Style { owner: owner(), token: 147 };
/// Ready’s sign-in ending below Model’s line.
pub const WELCOME_END: Style = Style { owner: owner(), token: 149 };
/// The small note below Ready’s disabled action.
pub const WELCOME_TINY: Style = Style { owner: owner(), token: 150 };
/// Model’s forge status beside its choices.
pub const WELCOME_STATUS: Style = Style { owner: owner(), token: 151 };
/// A private repository's tag in the first-run picker.
pub const REPOSITORY_PRIVATE: Style = Style { owner: owner(), token: 152 };
/// A repository radio, its native label and optional privacy tag on one row.
pub const REPOSITORY_CHOICE: Style = Style { owner: owner(), token: 153 };
/// Ready's project button and optional Forgejo link.
pub const WELCOME_ACTIONS: Style = Style { owner: owner(), token: 154 };
/// The selected repository row in the first-run picker.
pub const REPOSITORY_SELECTED: Style = Style { owner: owner(), token: 155 };
/// The setup card's forge and model lines in one compact block.
pub const WELCOME_SETUP_DESCRIPTION: Style = Style { owner: owner(), token: 156 };
/// The opening welcome’s software factory tagline.
pub const WELCOME_TAGLINE: Style = Style { owner: owner(), token: 157 };
/// The banner's project switcher (temper/docs/design/client/view.md, 1).
pub const PROJECTS: Style = Style { owner: owner(), token: 159 };
/// The banner's way out of the playground (temper/docs/design/client/pages/welcome.md, 2).
pub const LEAVE_PLAYGROUND: Style = Style { owner: owner(), token: 160 };
/// The switcher's Rename, at the end of the open project's row (temper/docs/design/client/view-navigation.md, 1).
pub const PROJECT_RENAME: Style = Style { owner: owner(), token: 161 };
/// The switcher's new project, its list's last row (temper/docs/design/client/view-navigation.md, 1).
pub const PROJECT_NEW: Style = Style { owner: owner(), token: 162 };
/// The open project's row while it is renamed (temper/docs/design/client/view-navigation.md, 1).
pub const PROJECT_RENAME_FORM: Style = Style { owner: owner(), token: 163 };
/// The Welcome step's temper box paragraph under its cards (client/pages/welcome.md, 1).
pub const WELCOME_BOX_NOTE: Style = Style { owner: owner(), token: 766 };
/// The welcome's sheet for Forgejo on this machine, a modal dialog over the
/// Forge step (temper/docs/design/client/pages/README.md).
pub const WELCOME_SHEET: Style = Style { owner: owner(), token: 165 };
/// The sheet's heading and its line under it.
pub const WELCOME_SHEET_HEAD: Style = Style { owner: owner(), token: 166 };
/// What Forgejo starts with: the sheet's choices, a fieldset.
pub const WELCOME_START: Style = Style { owner: owner(), token: 167 };
/// The choices' legend.
pub const WELCOME_LEGEND: Style = Style { owner: owner(), token: 168 };
/// One choice as a card: its button, its name and its line.
pub const WELCOME_OPTION: Style = Style { owner: owner(), token: 169 };
/// The chosen one's own fields, under it.
pub const WELCOME_OPTION_MORE: Style = Style { owner: owner(), token: 170 };
/// The sheet's foot: Cancel, then Run on this machine.
pub const WELCOME_SHEET_FOOT: Style = Style { owner: owner(), token: 171 };
/// Ready's first project: its name's field, Create, and "Rename it
/// whenever you like.".
pub const WELCOME_PROJECT: Style = Style { owner: owner(), token: 172 };
/// The welcome forge's indeterminate setup bar (temper/docs/design/client/pages/README.md).
pub const FLOW_BUSY: Style = Style { owner: owner(), token: 173 };
/// The welcome forge's fetch meter (temper/docs/design/draft/archive/fetch-progress.md, 5 and 6).
/// No node carries it yet.
pub const FLOW_METER: Style = Style { owner: owner(), token: 174 };
/// The project settings (temper/docs/design/client/pages/README.md).
pub const SETTINGS: Style = Style { owner: owner(), token: 230 };
/// Native browser elements for the admin group, Model’s definition list and
/// the welcome sheet's choices.
pub const ELEMENTS: &[(skein_ui::Owner, skein_ui::Role, Style, &str)] = &[
    (owner(), skein_ui::Role::Slot, CHATS_INSIDE, "span"),
    (owner(), skein_ui::Role::Slot, PIECE_HEAD, "header"),
    (owner(), skein_ui::Role::Slot, PIECE_WAY_CARD, "span"),
    (owner(), skein_ui::Role::Text, PIECE_WAY_HEADLINE, "strong"),
    (owner(), skein_ui::Role::Group, USAGE, "span"),
    (owner(), skein_ui::Role::Group, USAGE_WINDOW, "span"),
    (owner(), skein_ui::Role::Group, USAGE_PACE, "span"),
    (owner(), skein_ui::Role::Meter, USAGE_BAR, "span"),
    (owner(), skein_ui::Role::Text, SETTINGS_DETAIL, "small"),
    (owner(), skein_ui::Role::Region, SETTINGS_PROPOSAL, "article"),
    (owner(), skein_ui::Role::ChoiceGroup, SHEET_FIELDSET, "fieldset"),
    (owner(), skein_ui::Role::Heading { level: 3 }, SHEET_FIELDSET, "legend"),
    (owner(), skein_ui::Role::Text, SHEET_MUTED, "small"),
    (owner(), skein_ui::Role::Region, ADMIN_FIRST, "fieldset"),
    (owner(), skein_ui::Role::Slot, WELCOME_SPIN, "span"),
    (owner(), skein_ui::Role::Slot, WELCOME_OK, "span"),
    (owner(), skein_ui::Role::ChoiceGroup, WELCOME_START, "fieldset"),
    (owner(), skein_ui::Role::Heading { level: 3 }, WELCOME_LEGEND, "legend"),
    (owner(), skein_ui::Role::Slot, MODEL_FACTS, "dl"),
    (owner(), skein_ui::Role::Term, MODEL_FACT, "dt"),
    (owner(), skein_ui::Role::Description, MODEL_FACT, "dd"),
    (owner(), skein_ui::Role::Heading { level: 3 }, ADMIN_LEGEND, "legend"),
];
/// The project's navigation frame (client/view-navigation.md, 1).
pub const RAIL: Style = Style { owner: owner(), token: 175 };
/// The rail's navigation entries.
pub const RAIL_NAV: Style = Style { owner: owner(), token: 176 };
/// The unnamed hairline before How work runs (client/view-navigation.md, 1).
pub const RAIL_SEP: Style = Style { owner: owner(), token: 646 };
/// The rail's new box.
pub const RAIL_NEW: Style = Style { owner: owner(), token: 177 };
/// The rail's status, Deployment and person.
pub const RAIL_FOOT: Style = Style { owner: owner(), token: 178 };
/// The browser’s night switch (temper/docs/design/client/view-navigation.md, 1).
pub const NIGHT_SWITCH: Style = Style { owner: owner(), token: 608 };
/// The browser's phone navigation.
pub const TABBAR: Style = Style { owner: owner(), token: 179 };
/// To begin's tab bar stays below a phone's Ask composer (client/view-navigation.md, 1).
pub const TABBAR_BEGINNING: Style = Style { owner: owner(), token: 647 };
/// Forge status in the welcome's column (client/pages/README.md).
pub const WELCOME_FORGE_STATUS: Style = Style { owner: owner(), token: 373 };
/// A Model way’s panel (client/pages/README.md).
pub const WELCOME_PANEL: Style = Style { owner: owner(), token: 365 };
/// A Model sign-in’s note (client/pages/README.md).
pub const WELCOME_AWAY: Style = Style { owner: owner(), token: 366 };
/// The waiting note’s external link (client/pages/README.md).
pub const WELCOME_AGAIN: Style = Style { owner: owner(), token: 460 };
/// The waiting page’s folded paste (client/pages/README.md).
pub const WELCOME_PASTE: Style = Style { owner: owner(), token: 461 };
/// A Model panel’s full-width secret field (client/pages/README.md).
pub const WELCOME_FIELD: Style = Style { owner: owner(), token: 368 };
/// The welcome’s command wrapper (temper/docs/design/client/pages/README.md).
pub const WELCOME_CMD_BOX: Style = Style { owner: owner(), token: 121 };
/// The welcome’s clipboard button (temper/docs/design/client/pages/README.md).
pub const WELCOME_COPY: Style = Style { owner: owner(), token: 367 };
/// The welcome’s terminal command (client/pages/README.md).
pub const WELCOME_CMD: Style = Style { owner: owner(), token: 369 };
/// The forge's spinning status marker.
pub const WELCOME_SPIN: Style = Style { owner: owner(), token: 361 };
/// The welcome's primary continuation.
pub const WELCOME_ACTS: Style = Style { owner: owner(), token: 362 };
/// The forge's connected tick.
pub const WELCOME_OK: Style = Style { owner: owner(), token: 363 };
/// The separator between the forge's name and its status.
pub const WELCOME_SEP: Style = Style { owner: owner(), token: 364 };
/// A handed-file row in the browser chat.
pub const HANDED_FILE: Style = Style { owner: owner(), token: 1316 };
/// The look's names (skein's ui/README.md, 8): styles by token, regions by number.
pub const NAMES: Names<'static> = Names {
    owner: owner(),
    prefix: b"temper",
    styles: &[
        b"temper-reserved-0",
        b"temper-navigation",
        b"temper-main",
        b"temper-card",
        b"temper-turn",
        b"temper-composer",
        b"temper-brand",
        b"temper-live",
        b"temper-connecting",
        b"temper-offline",
        b"temper-behind",
        b"temper-rows",
        b"temper-row",
        b"temper-entry",
        b"temper-status-yours",
        b"temper-status-held",
        b"temper-status-retrying",
        b"temper-status-active",
        b"temper-status-quiet",
        b"temper-time",
        b"temper-hint",
        b"temper-reserved-21",
        b"temper-accounts",
        b"temper-account-line",
        b"temper-agent-page",
        b"temper-taskbar",
        b"temper-thread",
        b"temper-message",
        b"temper-by-person",
        b"temper-by-agent",
        b"temper-by-tool",
        b"temper-by-system",
        b"temper-who",
        b"temper-says",
        b"temper-work",
        b"temper-marker",
        b"temper-cards",
        b"temper-composer-area",
        b"temper-page",
        b"temper-pagebar",
        b"temper-heading",
        b"temper-filters",
        b"temper-updates",
        b"temper-meta",
        b"temper-title",
        b"temper-details",
        b"temper-kind-proposal",
        b"temper-kind-question",
        b"temper-kind-held",
        b"temper-kind-person-task",
        b"temper-kind-result",
        b"temper-kind-reply",
        b"temper-task-heading",
        b"temper-task-card",
        b"temper-plan",
        b"temper-plan-row",
        b"temper-plan-hold",
        b"temper-retired-events",
        b"temper-status-done",
        b"temper-choice",
        b"temper-accounts-page",
        b"temper-adoption-page",
        b"temper-reserved-62",
        b"temper-refusal",
        b"temper-steps",
        b"temper-step",
        b"temper-step-done",
        b"temper-context",
        b"temper-reserved-68",
        b"temper-retired-task-contract",
        b"temper-retired-task-budget",
        b"temper-plan-spend",
        b"temper-dependencies",
        b"temper-status-waiting",
        b"temper-agent-lineage",
        b"temper-agent-brief",
        b"temper-agent-run",
        b"temper-agent-result",
        b"temper-repository",
        b"temper-task-acts",
        b"temper-agent-steer",
        b"temper-agent-foot",
        b"temper-task-amend",
        b"temper-ended",
        b"temper-day",
        b"temper-reserved-85",
        b"temper-change",
        b"temper-change-tag",
        b"temper-step-current",
        b"temper-change-hold",
        b"temper-gate",
        b"temper-plan-done",
        b"temper-nav-count",
        b"temper-proposal-facts",
        b"temper-empty",
        b"temper-proposal-kicker",
        b"temper-inbox-tag",
        b"temper-subtle-count",
        b"temper-kind-menu",
        b"temper-wait",
        b"temper-update-time",
        b"temper-welcome",
        b"temper-welcome-steps",
        b"temper-welcome-step",
        b"temper-welcome-choices",
        b"temper-welcome-card",
        b"temper-welcome-lead",
        b"temper-welcome-muted",
        b"temper-welcome-after",
        b"temper-welcome-foot",
        b"temper-flow-steps",
        b"temper-flow-step",
        b"temper-flow-done",
        b"temper-flow-card",
        b"temper-flow-muted",
        b"temper-flow-progress",
        b"temper-nav-needs",
        b"temper-nav-limited",
        b"temper-connect-forge",
        b"temper-flow-code",
        b"temper-forges",
        b"temper-welcome-cmd-box",
        b"temper-setup-strip",
        b"temper-reserved-123",
        b"temper-reserved-124",
        b"temper-flow-primary",
        b"temper-flow-failed",
        b"temper-flow-pair",
        b"temper-welcome-intro",
        b"temper-project-empty",
        b"temper-flow-secondary",
        b"temper-flow-quiet",
        b"temper-flow-choices",
        b"temper-flow-choice",
        b"temper-flow-actions",
        b"temper-flow-field",
        b"temper-flow-facts",
        b"temper-model-choices",
        b"temper-flow-details",
        b"temper-model-key",
        b"temper-admin-first",
        b"temper-admin-legend",
        b"temper-model-facts",
        b"temper-model-actions",
        b"temper-flow-subtitle",
        b"temper-model-description",
        b"temper-model-fact",
        b"temper-model-sign-in",
        b"temper-reserved-148",
        b"temper-welcome-end",
        b"temper-welcome-tiny",
        b"temper-welcome-status",
        b"temper-repository-private",
        b"temper-repository-choice",
        b"temper-welcome-actions",
        b"temper-repository-selected",
        b"temper-welcome-setup-description",
        b"temper-welcome-tagline",
        b"temper-reserved-158",
        b"temper-projects",
        b"temper-leave-playground",
        b"temper-project-rename",
        b"temper-project-new",
        b"temper-project-rename-form",
        b"temper-reserved-164",
        b"temper-welcome-sheet",
        b"temper-welcome-sheet-head",
        b"temper-welcome-start",
        b"temper-welcome-legend",
        b"temper-welcome-option",
        b"temper-welcome-option-more",
        b"temper-welcome-sheet-foot",
        b"temper-welcome-project",
        b"temper-flow-busy",
        b"temper-flow-meter",
        b"temper-rail",
        b"temper-rail-nav",
        b"temper-rail-new",
        b"temper-rail-foot",
        b"temper-tabbar",
        b"temper-changes",
        b"temper-retired-changes-more",
        b"temper-retired-changes-mono",
        b"temper-retired-changes-running",
        b"temper-changes-red",
        b"temper-reserved-185",
        b"temper-reserved-186",
        b"temper-reserved-187",
        b"temper-reserved-188",
        b"temper-reserved-189",
        b"temper-projects-menu",
        b"temper-projects-acts",
        b"temper-projects-repo",
        b"temper-projects-more",
        b"temper-projects-row",
        b"temper-repository-link",
        b"temper-projects-phone",
        b"temper-reserved-197",
        b"temper-reserved-198",
        b"temper-reserved-199",
        b"temper-home",
        b"temper-home-intro",
        b"temper-home-kicker",
        b"temper-home-lede",
        b"temper-home-begin",
        b"temper-home-steps",
        b"temper-home-step",
        b"temper-home-acts",
        b"temper-home-primary",
        b"temper-home-quiet",
        b"temper-reserved-210",
        b"temper-reserved-211",
        b"temper-reserved-212",
        b"temper-home-done",
        b"temper-home-needs",
        b"temper-home-head",
        b"temper-home-signal",
        b"temper-home-in-a-row",
        b"temper-home-rows",
        b"temper-home-when",
        b"temper-home-empty",
        b"temper-home-chats",
        b"temper-home-cta",
        b"temper-home-cta-go",
        b"temper-ask",
        b"temper-ask-meta",
        b"temper-ask-question",
        b"temper-ask-choices",
        b"temper-ask-quiet",
        b"temper-home-tag",
        b"temper-settings",
        b"temper-home-skip",
        b"temper-home-note",
        b"temper-home-ledes",
        b"temper-session",
        b"temper-session-top",
        b"temper-session-foot",
        b"temper-session-composer",
        b"temper-session-hint",
        b"temper-convo",
        b"temper-crumbs",
        b"temper-back",
        b"temper-trail",
        b"temper-byline",
        b"temper-starter",
        b"temper-starters",
        b"temper-session-right",
        b"temper-chat-rename",
        b"temper-reserved-248",
        b"temper-reserved-249",
        b"temper-reserved-250",
        b"temper-reserved-251",
        b"temper-reserved-252",
        b"temper-meta-line",
        b"temper-chats-page",
        b"temper-chats-intro",
        b"temper-chats-kicker",
        b"temper-reserved-257",
        b"temper-chats-band",
        b"temper-chats-tag",
        b"temper-chats-section",
        b"temper-chats-section-head",
        b"temper-chats-act",
        b"temper-chats-more",
        b"temper-chats-rows",
        b"temper-chats-row",
        b"temper-chats-row-ended",
        b"temper-reserved-267",
        b"temper-chats-line",
        b"temper-state-needs",
        b"temper-goals",
        b"temper-goals-intro",
        b"temper-goals-kicker",
        b"temper-goals-headline",
        b"temper-goals-lede",
        b"temper-goals-byline",
        b"temper-goals-section",
        b"temper-goals-section-head",
        b"temper-goals-section-title",
        b"temper-goals-signal",
        b"temper-goals-empty",
        b"temper-goals-facts",
        b"temper-goals-rows",
        b"temper-goals-row",
        b"temper-goals-row-ended",
        b"temper-goals-top",
        b"temper-goals-line",
        b"temper-goals-filters",
        b"temper-goals-more",
        b"temper-goals-state-needs",
        b"temper-goals-state-running",
        b"temper-goals-state-planning",
        b"temper-goals-state-paused",
        b"temper-goals-state-landed",
        b"temper-goals-state-closed",
        b"temper-reserved-295",
        b"temper-reserved-296",
        b"temper-reserved-297",
        b"temper-reserved-298",
        b"temper-reserved-299",
        b"temper-toast",
        b"temper-needs",
        b"temper-reserved-302",
        b"temper-reserved-303",
        b"temper-reserved-304",
        b"temper-reserved-305",
        b"temper-flow-q",
        b"temper-ask-context",
        b"temper-ask-saw",
        b"temper-recommended",
        b"temper-rec",
        b"temper-pair",
        b"temper-ask-reply",
        b"temper-ask-reply-acts",
        b"temper-answered",
        b"temper-answered-label",
        b"temper-answered-undo",
        b"temper-reserved-317",
        b"temper-answered-section",
        b"temper-needs-home",
        b"temper-reserved-320",
        b"temper-thread-inner",
        b"temper-typing",
        b"temper-by-delegate",
        b"temper-turn-tool",
        b"temper-tool-file",
        b"temper-settings-proposal",
        b"temper-settings-proposal-title",
        b"temper-settings-proposal-state",
        b"temper-settings-proposal-superseded",
        b"temper-settings-proposal-ok",
        b"temper-settings-proposal-items",
        b"temper-settings-proposal-reason",
        b"temper-settings-proposal-acts",
        b"temper-settings-col",
        b"temper-settings-intro",
        b"temper-settings-kicker",
        b"temper-settings-headline",
        b"temper-settings-lede",
        b"temper-settings-tabs",
        b"temper-settings-body",
        b"temper-settings-setting",
        b"temper-settings-section",
        b"temper-settings-section-head",
        b"temper-settings-section-title",
        b"temper-settings-lines",
        b"temper-settings-when",
        b"temper-settings-band",
        b"temper-settings-quiet-band",
        b"temper-settings-tag",
        b"temper-settings-btn",
        b"temper-settings-primary",
        b"temper-settings-small",
        b"temper-settings-detail",
        b"temper-settings-end",
        b"temper-settings-checks",
        b"temper-settings-switch",
        b"temper-settings-toggle-row",
        b"temper-settings-text",
        b"temper-settings-facts",
        b"temper-settings-refusal",
        b"temper-welcome-spin",
        b"temper-welcome-acts",
        b"temper-welcome-ok",
        b"temper-welcome-sep",
        b"temper-welcome-panel",
        b"temper-welcome-away",
        b"temper-welcome-copy",
        b"temper-welcome-field",
        b"temper-welcome-cmd",
        b"temper-reserved-370",
        b"temper-home-copy",
        b"temper-home-small",
        b"temper-welcome-forge-status",
        b"temper-settings-row",
        b"temper-settings-path",
        b"temper-settings-empty",
        b"temper-goal",
        b"temper-goal-head",
        b"temper-goal-meta",
        b"temper-goal-byline",
        b"temper-goal-acts",
        b"temper-goal-btn",
        b"temper-goal-small",
        b"temper-goal-quiet",
        b"temper-goal-primary",
        b"temper-goal-band",
        b"temper-goal-band-tag",
        b"temper-goal-choices",
        b"temper-goal-two",
        b"temper-goal-report",
        b"temper-goal-title",
        b"temper-goal-typing",
        b"temper-goal-side",
        b"temper-goal-section",
        b"temper-goal-facts",
        b"temper-goal-bar",
        b"temper-goal-bar-landed",
        b"temper-goal-bar-running",
        b"temper-goal-line",
        b"temper-goal-line-running",
        b"temper-goal-line-needs",
        b"temper-goal-landed-fold",
        b"temper-goal-sent",
        b"temper-goal-you",
        b"temper-goal-composer-box",
        b"temper-goal-composer",
        b"temper-goal-hint",
        b"temper-goal-field",
        b"temper-goal-text",
        b"temper-sheet",
        b"temper-sheet-muted",
        b"temper-sheet-fieldset",
        b"temper-sheet-option",
        b"temper-sheet-link",
        b"temper-sheet-foot",
        b"temper-sheet-error",
        b"temper-mode-chat",
        b"temper-mode-split",
        b"temper-mode-draft",
        b"temper-doc",
        b"temper-doc-inner",
        b"temper-doc-path",
        b"temper-doc-sec",
        b"temper-doc-changed",
        b"temper-doc-note",
        b"temper-doc-muted",
        b"temper-seg",
        b"temper-seg-split",
        b"temper-rail-unfold",
        b"temper-start-over",
        b"temper-doc-flash",
        b"temper-doc-empty",
        b"temper-reserved-433",
        b"temper-home-facts",
        b"temper-home-byline",
        b"temper-chat-goal",
        b"temper-reserved-437",
        b"temper-reserved-438",
        b"temper-reserved-439",
        b"temper-reserved-440",
        b"temper-decided",
        b"temper-decision",
        b"temper-decision-took",
        b"temper-reserved-444",
        b"temper-decision-late",
        b"temper-decision-overturned",
        b"temper-decision-landed",
        b"temper-goals-progress",
        b"temper-reserved-449",
        b"temper-reserved-450",
        b"temper-reserved-451",
        b"temper-reserved-452",
        b"temper-reserved-453",
        b"temper-reserved-454",
        b"temper-reserved-455",
        b"temper-reserved-456",
        b"temper-reserved-457",
        b"temper-reserved-458",
        b"temper-reserved-459",
        b"temper-welcome-again",
        b"temper-welcome-paste",
        b"temper-rail-person",
        b"temper-settings-sign-out",
        b"temper-confirm",
        b"temper-confirm-fates",
        b"temper-confirm-acts",
        b"temper-confirm-do",
        b"temper-confirm-choices",
        b"temper-writing-end",
        b"temper-work-run",
        b"temper-work-running",
        b"temper-work-failed",
        b"temper-work-calls",
        b"temper-work-out",
        b"temper-latest",
        b"temper-thread-loading",
        b"temper-severity",
        b"temper-severity-low",
        b"temper-severity-medium",
        b"temper-severity-high",
        b"temper-chip-low",
        b"temper-chip-medium",
        b"temper-chip-high",
        b"temper-home-sevs",
        b"temper-reserved-485",
        b"temper-reserved-486",
        b"temper-finding-rows",
        b"temper-finding-when",
        b"temper-home-more",
        b"temper-reserved-490",
        b"temper-reserved-491",
        b"temper-reserved-492",
        b"temper-reserved-493",
        b"temper-reserved-494",
        b"temper-reserved-495",
        b"temper-reserved-496",
        b"temper-reserved-497",
        b"temper-reserved-498",
        b"temper-reserved-499",
        b"temper-top",
        b"temper-top-end",
        b"temper-outside",
        b"temper-outside-primary",
        b"temper-outside-secondary",
        b"temper-outside-acts",
        b"temper-outside-quiet",
        b"temper-approve-field",
        b"temper-reserved-508",
        b"temper-reserved-509",
        b"temper-reserved-510",
        b"temper-reserved-511",
        b"temper-reserved-512",
        b"temper-reserved-513",
        b"temper-reserved-514",
        b"temper-reserved-515",
        b"temper-welcome-status-why",
        b"temper-welcome-status-acts",
        b"temper-public-page",
        b"temper-public-intro",
        b"temper-public-lede",
        b"temper-public-rows",
        b"temper-public-row",
        b"temper-public-line",
        b"temper-public-facts",
        b"temper-public-section",
        b"temper-connect",
        b"temper-connect-cards",
        b"temper-connect-card",
        b"temper-connect-default",
        b"temper-connect-muted",
        b"temper-connect-yes",
        b"temper-connect-acts",
        b"temper-connect-primary",
        b"temper-connect-secondary",
        b"temper-connect-quiet",
        b"temper-connect-more",
        b"temper-connect-rows",
        b"temper-connect-row",
        b"temper-connect-panel",
        b"temper-connect-pair",
        b"temper-connect-one",
        b"temper-connect-title",
        b"temper-connect-cmd",
        b"temper-connect-waiting",
        b"temper-connect-how",
        b"temper-connect-steps",
        b"temper-connect-live",
        b"temper-connect-later",
        b"temper-connect-empty",
        b"temper-connect-confirm",
        b"temper-connect-list",
        b"temper-connect-bounded",
        b"temper-connect-none",
        b"temper-connect-count",
        b"temper-connect-sheet",
        b"temper-connect-sheet-head",
        b"temper-connect-sheet-body",
        b"temper-connect-sheet-foot",
        b"temper-connect-source",
        b"temper-connect-sources",
        b"temper-connect-says",
        b"temper-connect-addresses",
        b"temper-connect-alerts",
        b"temper-connect-failed",
        b"temper-connect-repos",
        b"temper-foot-row",
        b"temper-model",
        b"temper-model-fixed",
        b"temper-model-menu",
        b"temper-model-tag",
        b"temper-model-from",
        b"temper-model-note",
        b"temper-model-effort",
        b"temper-model-all",
        b"temper-model-back",
        b"temper-model-find",
        b"temper-model-long",
        b"temper-models-source",
        b"temper-models-ask",
        b"temper-models-add",
        b"temper-terminal",
        b"temper-terminal-light",
        b"temper-terminal-plex",
        b"temper-terminal-top",
        b"temper-terminal-where",
        b"temper-terminal-star",
        b"temper-terminal-place",
        b"temper-terminal-sep",
        b"temper-terminal-task",
        b"temper-terminal-acts",
        b"temper-terminal-btn",
        b"temper-terminal-run",
        b"temper-terminal-line",
        b"temper-terminal-hint",
        b"temper-terminal-head",
        b"temper-terminal-note",
        b"temper-reserved-597",
        b"temper-terminal-dismiss",
        b"temper-terminal-choices",
        b"temper-terminal-card",
        b"temper-terminal-card-line",
        b"temper-terminal-details",
        b"temper-approve",
        b"temper-approve-code",
        b"temper-approve-asked",
        b"temper-reserved-606",
        b"temper-reserved-607",
        b"temper-night-switch",
        b"temper-ways-base",
        b"temper-ways-auth",
        b"temper-ways-person",
        b"temper-ways-agent",
        b"temper-ways-code",
        b"temper-ways-main",
        b"temper-ways-words",
        b"temper-view",
        b"temper-view-muted",
        b"temper-view-card",
        b"temper-ways-path",
        b"temper-reserved-620",
        b"temper-reserved-621",
        b"temper-reserved-622",
        b"temper-reserved-623",
        b"temper-reserved-624",
        b"temper-ways-landing",
        b"temper-ways-end",
        b"temper-reserved-627",
        b"temper-reserved-628",
        b"temper-reserved-629",
        b"temper-reserved-630",
        b"temper-reserved-631",
        b"temper-reserved-632",
        b"temper-reserved-633",
        b"temper-reserved-634",
        b"temper-reserved-635",
        b"temper-reserved-636",
        b"temper-reserved-637",
        b"temper-reserved-638",
        b"temper-reserved-639",
        b"temper-reserved-640",
        b"temper-reserved-641",
        b"temper-reserved-642",
        b"temper-reserved-643",
        b"temper-reserved-644",
        b"temper-reserved-645",
        // Reserved for the rail, Work and Deployment (client/web/look.md)
        b"temper-rail-sep",
        b"temper-tabbar-beginning",
        b"temper-wait-row",
        b"temper-wait-overdue",
        b"temper-work-page",
        b"temper-work-intro",
        b"temper-work-kicker",
        b"temper-work-headline",
        b"temper-reserved-654",
        b"temper-work-landing",
        b"temper-work-filters",
        b"temper-work-chip",
        b"temper-work-current",
        b"temper-work-section",
        b"temper-work-section-head",
        b"temper-work-card",
        b"temper-work-from",
        b"temper-work-agent",
        b"temper-work-code",
        b"temper-work-person",
        b"temper-work-quote",
        b"temper-work-bar",
        b"temper-work-rows",
        b"temper-work-row",
        b"temper-work-byline",
        b"temper-work-mono",
        b"temper-work-choices",
        b"temper-work-choice",
        b"temper-work-recommended",
        b"temper-work-way",
        b"temper-how-wide",
        b"temper-how-way",
        b"temper-reserved-678",
        b"temper-reserved-679",
        b"temper-reserved-680",
        b"temper-how-reaches",
        b"temper-how-reach",
        b"temper-how-who-agent",
        b"temper-how-who-person",
        b"temper-how-reach-note",
        b"temper-reserved-686",
        b"temper-how-row",
        b"temper-decision-allowed",
        b"temper-why",
        b"temper-path",
        b"temper-need-row",
        b"temper-need-tell",
        b"temper-needs-head",
        b"temper-chip",
        b"temper-need-card",
        b"temper-need-from",
        b"temper-need-acts",
        b"temper-need-more",
        b"temper-chip-good",
        b"temper-chip-signal",
        b"temper-decided-head",
        b"temper-home-phone",
        b"temper-home-wide",
        b"temper-ask-line",
        b"temper-ways-maybe",
        b"temper-ways-why",
        b"temper-ways-rise-person",
        b"temper-ways-rise-agent",
        b"temper-ways-fade-person",
        b"temper-ways-fade-person-faint",
        b"temper-ways-fade-agent",
        b"temper-ways-fade-agent-faint",
        b"temper-ways-fade-base",
        b"temper-ways-kind-maybe",
        b"temper-team",
        b"temper-team-intro",
        b"temper-team-people",
        b"temper-team-person",
        b"temper-team-role",
        b"temper-team-line",
        b"temper-needs-bar",
        b"temper-reserved-722",
        b"temper-tabbar-ask",
        b"temper-remembered-rows",
        b"temper-remembered-acts",
        b"temper-only",
        b"temper-only-item",
        b"temper-only-q",
        b"temper-team-shared",
        b"temper-chips",
        b"temper-size-files",
        b"temper-how-follows",
        b"temper-how-follow",
        b"temper-how-chips",
        b"temper-how-who-code",
        b"temper-how-add",
        b"temper-how-rules",
        b"temper-how-table",
        b"temper-how-paths",
        b"temper-how-rules-note",
        b"temper-how-empty",
        b"temper-how-who-none",
        b"temper-team-rows",
        b"temper-team-row",
        b"temper-team-card",
        b"temper-team-head",
        b"temper-team-acts",
        b"temper-team-columns",
        b"temper-team-left",
        b"temper-team-right",
        b"temper-team-now",
        b"temper-team-kicker",
        b"temper-team-rules",
        b"temper-team-wakes",
        b"temper-team-wake-row",
        b"temper-team-wake-class",
        b"temper-team-sessions",
        b"temper-team-session",
        b"temper-team-session-time",
        b"temper-team-session-cost",
        b"temper-team-session-closing",
        b"temper-team-report",
        b"temper-team-areas",
        b"temper-team-routing",
        b"temper-team-talk",
        b"temper-welcome-box-note",
        b"temper-status-line",
        b"temper-status-star",
        b"temper-status-working",
        b"temper-doc-acts",
        b"temper-doc-write-up",
        b"temper-tell",
        b"temper-tell-page",
        b"temper-tell-top",
        b"temper-tell-head",
        b"temper-tell-card",
        b"temper-tell-field",
        b"temper-tell-meta",
        b"temper-tell-acts",
        b"temper-tell-link",
        b"temper-tell-context",
        b"temper-reserved-782",
        b"temper-reserved-783",
        b"temper-reserved-784",
        b"temper-reserved-785",
        b"temper-reserved-786",
        b"temper-reserved-787",
        b"temper-reserved-788",
        b"temper-reserved-789",
        b"temper-group-context",
        b"temper-group-card",
        b"temper-finding-title",
        b"temper-goals-state-waits",
        b"temper-ms-strip",
        b"temper-ms-done",
        b"temper-ms-live",
        b"temper-ms-needs",
        b"temper-ms-waits",
        b"temper-ms-failed",
        b"temper-ms-tag",
        b"temper-ms-row",
        b"temper-goals-group",
        b"temper-goals-group-rows",
        b"temper-work-milestone",
        b"temper-ms-card",
        b"temper-ms-fold",
        b"temper-ms-landed",
        b"temper-ms-change",
        b"temper-ms-mark",
        b"temper-ms-goal",
        b"temper-work-from-quiet",
        b"temper-reserved-812",
        b"temper-reserved-813",
        b"temper-home-decided",
        b"temper-reserved-815",
        b"temper-reserved-816",
        b"temper-reserved-817",
        b"temper-reserved-818",
        b"temper-reserved-819",
        b"temper-home-compact",
        b"temper-reserved-821",
        b"temper-reserved-822",
        b"temper-reserved-823",
        b"temper-reserved-824",
        b"temper-reserved-825",
        b"temper-reserved-826",
        b"temper-reserved-827",
        b"temper-reserved-828",
        b"temper-reserved-829",
        b"temper-ms-from",
        b"temper-account-check",
        b"temper-account-pays",
        b"temper-account-acts",
        b"temper-account-remove",
        b"temper-account-move",
        b"temper-account-up",
        b"temper-account-down",
        b"temper-work-attention",
        b"temper-work-attention-line",
        b"temper-reserved-840",
        b"temper-reserved-841",
        b"temper-reserved-842",
        b"temper-reserved-843",
        b"temper-reserved-844",
        b"temper-reserved-845",
        b"temper-usage",
        b"temper-usage-window",
        b"temper-usage-name",
        b"temper-usage-bar",
        b"temper-usage-used",
        b"temper-usage-pace",
        b"temper-usage-fills",
        b"temper-usage-warned",
        b"temper-usage-limited",
        b"temper-home-progress-rows",
        b"temper-home-purpose",
        b"temper-home-purpose-line",
        b"temper-home-purpose-caret",
        b"temper-home-purpose-name",
        b"temper-goal-wait",
        b"temper-need-overdue",
        b"temper-trial-limit-passed",
        b"temper-how-file",
        b"temper-reserved-864",
        b"temper-reserved-865",
        b"temper-reserved-866",
        b"temper-reserved-867",
        b"temper-reserved-868",
        b"temper-reserved-869",
        b"temper-home-progress-note",
        b"temper-home-purpose-pieces",
        b"temper-reserved-872",
        b"temper-home-top-line",
        b"temper-home-top-states",
        b"temper-home-switch",
        b"temper-home-hidden",
        b"temper-home-refresh",
        b"temper-home-area",
        b"temper-home-brief",
        b"temper-home-points",
        b"temper-home-tiles",
        b"temper-home-list",
        b"temper-home-progress",
        b"temper-home-tile",
        b"temper-home-empty-row",
        b"temper-reserved-886",
        b"temper-reserved-887",
        b"temper-reserved-888",
        b"temper-reserved-889",
        b"temper-home-tile-label",
        b"temper-home-tile-number",
        b"temper-home-tile-foot",
        b"temper-home-tile-line",
        b"temper-home-tile-red",
        b"temper-home-tile-hours",
        b"temper-home-tile-hour",
        b"temper-home-tile-after-read",
        b"temper-home-tile-running",
        b"temper-home-tile-tasks-foot",
        b"temper-home-pale",
        b"temper-home-pale-row",
        b"temper-home-writing",
        b"temper-home-spinner",
        b"temper-home-writing-time",
        b"temper-home-tile-wide-only",
        b"temper-home-tile-narrow-only",
        b"temper-home-tile-kind",
        b"temper-home-tile-kind-1",
        b"temper-home-tile-kind-2",
        b"temper-home-tile-kind-3",
        b"temper-home-tile-kind-4",
        b"temper-home-tile-kind-5",
        b"temper-home-tile-faded",
        b"temper-home-tile-branch-clip",
        b"temper-home-tile-landed-number",
        b"temper-home-tile-tasks-suffix",
        b"temper-home-tile-work-lines",
        b"temper-home-tile-branch",
        b"temper-home-tile-caption",
        b"temper-need-nav",
        b"temper-reserved-921",
        b"temper-ask-pager",
        b"temper-home-tile-work-accent",
        b"temper-home-tile-work-state",
        b"temper-home-tile-work-signal",
        b"temper-home-tile-work-repairing",
        b"temper-home-tile-work-landing",
        b"temper-home-tile-work-moving",
        b"temper-home-tile-work-muted",
        b"temper-home-tile-task-phases",
        b"temper-home-tile-task-idle",
        b"temper-home-tile-task-queued",
        b"temper-home-tile-task-waiting",
        b"temper-home-tile-task-closing",
        b"temper-home-tile-task-stuck",
        b"temper-home-tile-task-paused",
        b"temper-tasks-page",
        b"temper-tasks-row",
        b"temper-retired-tasks-row-top",
        b"temper-tasks-kind",
        b"temper-tasks-age",
        b"temper-tasks-why",
        b"temper-tasks-untitled",
        b"temper-tasks-signal",
        b"temper-retired-tasks-sheet",
        b"temper-retired-tasks-agent",
        b"temper-retired-tasks-sheet-head",
        b"temper-retired-tasks-sheet-title",
        b"temper-retired-tasks-sheet-facts",
        b"temper-tasks-fact",
        b"temper-tasks-fact-label",
        b"temper-retired-tasks-calls",
        b"temper-tasks-call",
        b"temper-tasks-call-input",
        b"temper-tasks-call-outcome",
        b"temper-retired-tasks-call-acts",
        b"temper-tasks-title",
        b"temper-tasks-result",
        b"temper-retired-tasks-log-slot",
        b"temper-tasks-knob",
        b"temper-tasks-knob-label",
        b"temper-tasks-kind-name",
        b"temper-tasks-row-words",
        b"temper-tasks-phase",
        b"temper-tasks-row-running",
        b"temper-reserved-966",
        b"temper-reserved-967",
        b"temper-reserved-968",
        b"temper-reserved-969",
        b"temper-tasks-turn",
        b"temper-tasks-turn-clock",
        b"temper-tasks-turn-body",
        b"temper-tasks-turn-input",
        b"temper-tasks-turn-input-whole",
        b"temper-tasks-turn-words",
        b"temper-tasks-turn-thinking",
        b"temper-tasks-run",
        b"temper-reserved-978",
        b"temper-reserved-979",
        b"temper-tasks-detail",
        b"temper-tasks-detail-head",
        b"temper-tasks-detail-title",
        b"temper-tasks-detail-facts",
        b"temper-tasks-transcript",
        b"temper-tasks-transcript-head",
        b"temper-tasks-transcript-tail",
        b"temper-tasks-detail-body",
        b"temper-tasks-transcript-scroll",
        b"temper-tasks-transcript-latest",
        b"temper-output",
        b"temper-output-process",
        b"temper-output-log",
        b"temper-output-stderr",
        b"temper-output-gap",
        b"temper-output-end",
        b"temper-rail-chat",
        b"temper-new-chat-sheet",
        b"temper-new-chat-prompt",
        b"temper-new-chat-foot",
        b"temper-how-optional",
        b"temper-how-kicker",
        b"temper-decision-row",
        b"temper-decision-time",
        b"temper-decision-words",
        b"temper-decision-question",
        b"temper-decision-status",
        b"temper-decision-detail-kind",
        b"temper-decision-fact-wide",
        b"temper-decision-act",
        b"temper-need-detail",
        b"temper-need-box",
        b"temper-need-head",
        b"temper-need-kind",
        b"temper-need-row-words",
        b"temper-need-row-title",
        b"temper-need-row-source",
        b"temper-need-unread",
        b"temper-need-age",
        b"temper-need-fact-wide",
        b"temper-catalogue-layout",
        b"temper-catalogue-tabs",
        b"temper-catalogue-tab",
        b"temper-catalogue-selected",
        b"temper-catalogue-pane",
        b"temper-catalogue-muted",
        b"temper-catalogue-removed",
        b"temper-catalogue-pill",
        b"temper-catalogue-line",
        b"temper-catalogue-pane-head",
        b"temper-catalogue-acts",
        b"temper-catalogue-quiet",
        b"temper-reserved-1032",
        b"temper-catalogue-gallery",
        b"temper-catalogue-gallery-row",
        b"temper-catalogue-name",
        b"temper-catalogue-foot",
        b"temper-catalogue-foot-acts",
        b"temper-catalogue-status",
        b"temper-catalogue-note",
        b"temper-catalogue-guard",
        b"temper-need-body",
        b"temper-need-answered-status",
        b"temper-tasks-transcript-box",
        b"temper-reserved-1044",
        b"temper-ask-cards",
        b"temper-ask-explain",
        b"temper-ask-configure",
        b"temper-ask-icon",
        b"temper-ask-q",
        b"temper-ask-d",
        b"temper-tasks-question",
        b"temper-tasks-kind-open",
        b"temper-tasks-waiting",
        b"temper-tasks-answer",
        b"temper-tasks-answer-head",
        b"temper-tasks-answer-label",
        b"temper-tasks-answer-when",
        b"temper-tasks-answer-words",
        b"temper-tasks-asked",
        b"temper-tasks-offered",
        b"temper-tasks-offered-tag",
        b"temper-tasks-offered-rec",
        b"temper-tasks-offered-chosen",
        b"temper-reserved-1064",
        b"temper-reserved-1065",
        b"temper-reserved-1066",
        b"temper-reserved-1067",
        b"temper-reserved-1068",
        b"temper-reserved-1069",
        b"temper-way-rail",
        b"temper-way-rail-figure",
        b"temper-way-rail-stops",
        b"temper-way-rail-disclosure",
        b"temper-way-rail-card",
        b"temper-way-rail-who",
        b"temper-way-rail-line",
        b"temper-way-rail-facts",
        b"temper-way-rail-key",
        b"temper-way-rail-key-model",
        b"temper-way-rail-key-person",
        b"temper-way-rail-key-code",
        b"temper-way-rail-hint",
        b"temper-way-rail-axis",
        b"temper-way-rail-axis-top",
        b"temper-way-rail-road",
        b"temper-way-rail-fade-top",
        b"temper-way-rail-fade-base",
        b"temper-way-rail-band",
        b"temper-way-rail-band-words",
        b"temper-way-rail-stop",
        b"temper-way-rail-hit",
        b"temper-way-rail-mark",
        b"temper-way-rail-person",
        b"temper-way-rail-model",
        b"temper-way-rail-code",
        b"temper-way-rail-needed",
        b"temper-way-rail-bar",
        b"temper-way-rail-final",
        b"temper-way-rail-words",
        b"temper-way-rail-over",
        b"temper-way-rail-gather",
        b"temper-way-rail-many",
        b"temper-way-rail-join-builds",
        b"temper-way-rail-join-goals",
        b"temper-way-rail-many-gathered",
        b"temper-way-rail-join-builds-gathered",
        // Marks added by the browser's rail replay.
        b"temper-way-rail-trail",
        b"temper-way-rail-dot",
        b"temper-reserved-1109",
        b"temper-reserved-1110",
        b"temper-reserved-1111",
        b"temper-reserved-1112",
        b"temper-reserved-1113",
        b"temper-reserved-1114",
        b"temper-reserved-1115",
        b"temper-reserved-1116",
        b"temper-reserved-1117",
        b"temper-reserved-1118",
        b"temper-reserved-1119",
        b"temper-reserved-1120",
        b"temper-reserved-1121",
        b"temper-reserved-1122",
        b"temper-reserved-1123",
        b"temper-reserved-1124",
        b"temper-reserved-1125",
        b"temper-reserved-1126",
        b"temper-reserved-1127",
        b"temper-reserved-1128",
        b"temper-reserved-1129",
        b"temper-flight-rows",
        b"temper-flight-line",
        b"temper-flight-tag",
        b"temper-flight-name",
        b"temper-flight-link",
        b"temper-flight-reds",
        b"temper-flight-bar",
        b"temper-flight-segments",
        b"temper-flight-share",
        b"temper-flight-done",
        b"temper-flight-live",
        b"temper-flight-waiting",
        b"temper-flight-rest",
        b"temper-flight-count",
        b"temper-flight-state",
        b"temper-flight-signal",
        b"temper-flight-good",
        b"temper-flight-muted",
        b"temper-flight-detail",
        b"temper-flight-mark",
        b"temper-work-history",
        b"temper-work-ended-rows",
        b"temper-flight-check",
        b"temper-reserved-1153",
        b"temper-reserved-1154",
        b"temper-work-day-row",
        b"temper-work-day-time",
        b"temper-work-day-check",
        b"temper-work-day-title",
        b"temper-work-day-inside",
        b"temper-work-day-commit",
        b"temper-work-day-fold",
        b"temper-flight-way-1",
        b"temper-flight-way-2",
        b"temper-flight-way-3",
        b"temper-flight-way-4",
        b"temper-flight-way-5",
        b"temper-flight-way-6",
        b"temper-flight-way-other",
        b"temper-flight-recipe",
        b"temper-catalogue-move",
        b"temper-tell-foot",
        b"temper-role-status-update",
        b"temper-reserved-1173",
        b"temper-playground-guide",
        b"temper-playground-tour",
        b"temper-playground-close",
        b"temper-reserved-1177",
        b"temper-playground-foot",
        b"temper-reserved-1179",
        b"temper-piece",
        b"temper-piece-head",
        b"temper-piece-top",
        b"temper-piece-trail",
        b"temper-piece-acts",
        b"temper-piece-title",
        b"temper-piece-now",
        b"temper-piece-progress",
        b"temper-piece-facts",
        b"temper-welcome-starting",
        b"temper-piece-need",
        b"temper-piece-need-kicker",
        b"temper-piece-need-dot",
        b"temper-piece-need-row",
        b"temper-piece-need-q",
        b"temper-piece-answer",
        b"temper-piece-need-when",
        b"temper-piece-tell",
        b"temper-reserved-1198",
        b"temper-piece-fact",
        b"temper-welcome-held",
        b"temper-piece-events",
        b"temper-piece-day",
        b"temper-piece-event",
        b"temper-piece-dot",
        b"temper-piece-dot-start",
        b"temper-piece-dot-step",
        b"temper-piece-dot-good",
        b"temper-piece-dot-ask",
        b"temper-piece-dot-you",
        b"temper-piece-dot-red",
        b"temper-piece-dot-aside",
        b"temper-flight-empty",
        b"temper-flight-sweep",
        b"temper-status-title",
        b"temper-home-point-landed",
        b"temper-home-point-moving",
        b"temper-home-point-trouble",
        b"temper-home-point-needs",
        b"temper-playground-head",
        b"temper-playground-mark",
        b"temper-playground-label",
        b"temper-playground-tours",
        b"temper-playground-card-pair",
        b"temper-playground-card-milestone",
        b"temper-playground-card-icon",
        b"temper-playground-card-title",
        b"temper-playground-card-length",
        b"temper-playground-terminal",
        b"temper-playground-quiet",
        b"temper-playground-card-started",
        b"temper-piece-run",
        b"temper-playground-panel",
        b"temper-playground-panel-head",
        b"temper-playground-panel-mark",
        b"temper-playground-panel-name",
        b"temper-playground-panel-what",
        b"temper-playground-panel-body",
        b"temper-playground-panel-tours",
        b"temper-playground-tour-pair",
        b"temper-playground-tour-milestone",
        b"temper-playground-tour-head",
        b"temper-playground-tour-icon",
        b"temper-playground-tour-count",
        b"temper-playground-steps",
        b"temper-playground-done",
        b"temper-playground-ahead",
        b"temper-playground-yours",
        b"temper-playground-working",
        b"temper-playground-live",
        b"temper-playground-finished",
        b"temper-playground-node",
        b"temper-playground-step",
        b"temper-playground-was",
        b"temper-playground-go",
        b"temper-playground-look",
        b"temper-playground-term",
        b"temper-playground-here",
        b"temper-playground-elapsed",
        b"temper-playground-next",
        b"temper-playground-panel-foot",
        b"temper-playground-panel-acts",
        b"temper-playground-busy",
        b"temper-playground-restarting",
        b"temper-playground-bar",
        b"temper-playground-sheet",
        b"temper-playground-compact",
        b"temper-how-own",
        b"temper-how-own-words",
        b"temper-how-own-more",
        b"temper-how-gallery-deck",
        b"temper-how-gallery-card",
        b"temper-how-gallery-sketch",
        b"temper-how-gallery-card-words",
        b"temper-how-gallery-card-title",
        b"temper-how-gallery-card-detail",
        b"temper-how-gallery-card-go",
        b"temper-gallery",
        b"temper-gallery-head",
        b"temper-gallery-kicker",
        b"temper-gallery-head-end",
        b"temper-gallery-count",
        b"temper-gallery-close",
        b"temper-gallery-track",
        b"temper-gallery-slide",
        b"temper-gallery-slide-head",
        b"temper-gallery-name",
        b"temper-gallery-line",
        b"temper-gallery-none",
        b"temper-gallery-foot",
        b"temper-gallery-hint",
        b"temper-gallery-nav",
        b"temper-gallery-prev",
        b"temper-gallery-dots",
        b"temper-gallery-next",
        b"temper-how-delete",
        b"temper-how-delete-words",
        b"temper-how-delete-title",
        b"temper-how-delete-detail",
        b"temper-how-delete-button",
        b"temper-way-rail-banded",
        b"temper-gallery-dot",
        b"temper-playground-goes",
        b"temper-playground-panel-top",
        b"temper-playground-fold",
        b"temper-playground-folded",
        b"temper-playground-mini",
        b"temper-playground-mini-live",
        b"temper-playground-mini-yours",
        b"temper-playground-mini-working",
        b"temper-playground-desktop",
        b"temper-need-from-of",
        b"temper-need-asked-as",
        b"temper-need-asked-quote",
        b"temper-reserved-1314",
        b"temper-reserved-1315",
        b"temper-handed-file",
        b"temper-piece-way",
        b"temper-piece-way-headline",
        b"temper-piece-pull",
        b"temper-piece-live",
        b"temper-piece-kind",
        b"temper-piece-why",
        b"temper-piece-way-card",
        b"temper-new-chat-caret",
        b"temper-new-chat-hint",
        b"temper-chats-head",
        b"temper-chats-headline",
        b"temper-chats-signal",
        b"temper-chats-facts",
        b"temper-chats-fact",
        b"temper-chats-name",
        b"temper-chats-inside",
        b"temper-chats-meta",
        b"temper-tabbar-chats",
    ],
    regions: &[b"temper-link"],
};

pub const WHY: Style = Style { owner: owner(), token: 689 };
pub const NEED_PATH: Style = Style { owner: owner(), token: 690 };

/// Needs you (temper/docs/design/client/pages/README.md).
pub const NEEDS: Style = Style { owner: owner(), token: 301 };
/// The need page's previous and next controls (temper/docs/design/client/pages/needs-you.md, 1).
pub const NEED_NAV: Style = Style { owner: owner(), token: 920 };
// These tokens are still named by the gallery's fixtures.
pub const ASK_PAGER: Style = Style { owner: owner(), token: 922 };
pub const NEEDS_HEAD: Style = Style { owner: owner(), token: 693 };
pub const NEEDS_BAR: Style = Style { owner: owner(), token: 721 };
/// An overdue need's from line (client/pages/needs-you.md, 1).
pub const NEED_OVERDUE: Style = Style { owner: owner(), token: 861 };

/// Needs you (temper/docs/design/client/pages/README.md).
pub const FLOW_Q: Style = Style { owner: owner(), token: 306 };

/// Needs you (temper/docs/design/client/pages/README.md).
pub const ASK_CONTEXT: Style = Style { owner: owner(), token: 307 };

/// Needs you (temper/docs/design/client/pages/README.md).
pub const ASK_SAW: Style = Style { owner: owner(), token: 308 };

/// Needs you (temper/docs/design/client/pages/README.md).
pub const RECOMMENDED: Style = Style { owner: owner(), token: 309 };

/// Needs you (temper/docs/design/client/pages/README.md).
pub const REC: Style = Style { owner: owner(), token: 310 };

/// Needs you (temper/docs/design/client/pages/README.md).
pub const PAIR: Style = Style { owner: owner(), token: 311 };

/// Needs you (temper/docs/design/client/pages/README.md).
pub const ASK_REPLY: Style = Style { owner: owner(), token: 312 };

/// Needs you (temper/docs/design/client/pages/README.md).
pub const ASK_REPLY_ACTS: Style = Style { owner: owner(), token: 313 };

/// Needs you (temper/docs/design/client/pages/README.md).
pub const ANSWERED: Style = Style { owner: owner(), token: 314 };

/// Needs you (temper/docs/design/client/pages/README.md).
pub const ANSWERED_LABEL: Style = Style { owner: owner(), token: 315 };

/// Needs you (temper/docs/design/client/pages/README.md).
pub const ANSWERED_UNDO: Style = Style { owner: owner(), token: 316 };

/// Needs you (temper/docs/design/client/pages/README.md).
pub const ANSWERED_SECTION: Style = Style { owner: owner(), token: 318 };

/// Needs you (temper/docs/design/client/pages/README.md).
pub const NEEDS_HOME: Style = Style { owner: owner(), token: 319 };

/// Settings proposal cards (temper/docs/design/client/pages/settings.md, 2).
pub const SETTINGS_PROPOSAL: Style = Style { owner: owner(), token: 326 };
pub const SETTINGS_PROPOSAL_TITLE: Style = Style { owner: owner(), token: 327 };
pub const SETTINGS_PROPOSAL_STATE: Style = Style { owner: owner(), token: 328 };
pub const SETTINGS_PROPOSAL_SUPERSEDED: Style = Style { owner: owner(), token: 329 };
pub const SETTINGS_PROPOSAL_OK: Style = Style { owner: owner(), token: 330 };
pub const SETTINGS_PROPOSAL_ITEMS: Style = Style { owner: owner(), token: 331 };
pub const SETTINGS_PROPOSAL_REASON: Style = Style { owner: owner(), token: 332 };
pub const SETTINGS_PROPOSAL_ACTS: Style = Style { owner: owner(), token: 333 };
/// Remembered rows (temper/docs/design/client/pages/remembered.md).
pub const REMEMBERED_ROWS: Style = Style { owner: owner(), token: 724 };
/// Remembered row actions (temper/docs/design/client/pages/remembered.md).
pub const REMEMBERED_ACTS: Style = Style { owner: owner(), token: 725 };
/// Settings frame and rows (temper/docs/design/client/pages/README.md, Settings).
pub const SETTINGS_COL: Style = Style { owner: owner(), token: 334 };
pub const SETTINGS_INTRO: Style = Style { owner: owner(), token: 335 };
pub const SETTINGS_KICKER: Style = Style { owner: owner(), token: 336 };
pub const SETTINGS_HEADLINE: Style = Style { owner: owner(), token: 337 };
pub const SETTINGS_LEDE: Style = Style { owner: owner(), token: 338 };
pub const SETTINGS_TABS: Style = Style { owner: owner(), token: 339 };
pub const SETTINGS_BODY: Style = Style { owner: owner(), token: 340 };
pub const SETTINGS_SETTING: Style = Style { owner: owner(), token: 341 };
pub const SETTINGS_SECTION: Style = Style { owner: owner(), token: 342 };
pub const SETTINGS_SECTION_HEAD: Style = Style { owner: owner(), token: 343 };
pub const SETTINGS_SECTION_TITLE: Style = Style { owner: owner(), token: 344 };
pub const SETTINGS_LINES: Style = Style { owner: owner(), token: 345 };
pub const SETTINGS_WHEN: Style = Style { owner: owner(), token: 346 };
pub const SETTINGS_BAND: Style = Style { owner: owner(), token: 347 };
pub const SETTINGS_QUIET_BAND: Style = Style { owner: owner(), token: 348 };
pub const SETTINGS_TAG: Style = Style { owner: owner(), token: 349 };
pub const SETTINGS_BTN: Style = Style { owner: owner(), token: 350 };
pub const SETTINGS_PRIMARY: Style = Style { owner: owner(), token: 351 };
pub const SETTINGS_SMALL: Style = Style { owner: owner(), token: 352 };
pub const SETTINGS_DETAIL: Style = Style { owner: owner(), token: 353 };
pub const SETTINGS_END: Style = Style { owner: owner(), token: 354 };
pub const SETTINGS_CHECKS: Style = Style { owner: owner(), token: 355 };
pub const SETTINGS_SWITCH: Style = Style { owner: owner(), token: 356 };
pub const SETTINGS_TOGGLE_ROW: Style = Style { owner: owner(), token: 357 };
pub const SETTINGS_TEXT: Style = Style { owner: owner(), token: 358 };
pub const SETTINGS_FACTS: Style = Style { owner: owner(), token: 359 };
pub const SETTINGS_REFUSAL: Style = Style { owner: owner(), token: 360 };
pub const SETTINGS_ROW: Style = Style { owner: owner(), token: 374 };
pub const SETTINGS_PATH: Style = Style { owner: owner(), token: 375 };
pub const SETTINGS_EMPTY: Style = Style { owner: owner(), token: 376 };
/// A chat's document (temper/docs/design/client/pages/README.md).
pub const MODE_CHAT: Style = Style { owner: owner(), token: 417 };
/// A chat's document (temper/docs/design/client/pages/README.md).
pub const MODE_SPLIT: Style = Style { owner: owner(), token: 418 };
/// A chat's document (temper/docs/design/client/pages/README.md).
pub const MODE_DRAFT: Style = Style { owner: owner(), token: 419 };
/// A chat's document (temper/docs/design/client/pages/README.md).
pub const DOC: Style = Style { owner: owner(), token: 420 };
/// A chat's document (temper/docs/design/client/pages/README.md).
pub const DOC_INNER: Style = Style { owner: owner(), token: 421 };
/// A chat's document (temper/docs/design/client/pages/README.md).
pub const DOC_PATH: Style = Style { owner: owner(), token: 422 };
/// A chat's document (temper/docs/design/client/pages/README.md).
pub const DOC_SEC: Style = Style { owner: owner(), token: 423 };
/// A chat's document (temper/docs/design/client/pages/README.md).
pub const DOC_CHANGED: Style = Style { owner: owner(), token: 424 };
/// A chat's document (temper/docs/design/client/pages/README.md).
pub const DOC_NOTE: Style = Style { owner: owner(), token: 425 };
/// A chat's document (temper/docs/design/client/pages/README.md).
pub const DOC_MUTED: Style = Style { owner: owner(), token: 426 };
/// A chat's document (temper/docs/design/client/pages/README.md).
pub const SEG: Style = Style { owner: owner(), token: 427 };
/// A chat's document (temper/docs/design/client/pages/README.md).
pub const SEG_SPLIT: Style = Style { owner: owner(), token: 428 };
/// A chat's document (temper/docs/design/client/pages/README.md).
pub const RAIL_UNFOLD: Style = Style { owner: owner(), token: 429 };

/// An Ask temper chat’s fresh start (temper/docs/design/client/pages/README.md).
pub const START_OVER: Style = Style { owner: owner(), token: 430 };

/// A shown section (temper/docs/design/client/pages/README.md).
pub const DOC_FLASH: Style = Style { owner: owner(), token: 431 };

/// The unwritten document (client/pages/README.md).
pub const DOC_EMPTY: Style = Style { owner: owner(), token: 432 };
/// Home status (temper/docs/design/client/pages/README.md).
pub const HOME_FACTS: Style = Style { owner: owner(), token: 434 };
/// Home brief attribution (temper/docs/design/client/pages/README.md).
pub const HOME_BYLINE: Style = Style { owner: owner(), token: 435 };

/// A chat starts a goal or links its start (client/pages/README.md).
pub const CHAT_GOAL: Style = Style { owner: owner(), token: 436 };
/// Decision rows (temper/docs/design/client/pages/home-decisions.md, 1).
pub const DECIDED: Style = Style { owner: owner(), token: 441 };
pub const DECISION: Style = Style { owner: owner(), token: 442 };
pub const DECISION_ROW: Style = Style { owner: owner(), token: 1002 };
pub const DECISION_TIME: Style = Style { owner: owner(), token: 1003 };
pub const DECISION_WORDS: Style = Style { owner: owner(), token: 1004 };
pub const DECISION_QUESTION: Style = Style { owner: owner(), token: 1005 };
pub const DECISION_STATUS: Style = Style { owner: owner(), token: 1006 };
pub const DECISION_DETAIL_KIND: Style = Style { owner: owner(), token: 1007 };
pub const DECISION_FACT_WIDE: Style = Style { owner: owner(), token: 1008 };
pub const DECISION_ACT: Style = Style { owner: owner(), token: 1009 };
pub const DECISION_TOOK: Style = Style { owner: owner(), token: 443 };
pub const DECISION_LATE: Style = Style { owner: owner(), token: 445 };
pub const DECISION_OVERTURNED: Style = Style { owner: owner(), token: 446 };
pub const DECISION_LANDED: Style = Style { owner: owner(), token: 447 };

/// What allowed a decision (temper/docs/design/client/pages/README.md, Decided for you).
pub const DECISION_ALLOWED: Style = Style { owner: owner(), token: 688 };

/// The last word of a turn being written (client/pages/README.md).
pub const WRITING_END: Style = Style { owner: owner(), token: 469 };
/// A confirmation sheet (client/root.md, 1.6, The sheet).
pub const CONFIRM: Style = Style { owner: owner(), token: 464 };
/// A confirmation sheet (client/root.md, 1.6, The sheet).
pub const CONFIRM_FATES: Style = Style { owner: owner(), token: 465 };
/// A confirmation sheet (client/root.md, 1.6, The sheet).
pub const CONFIRM_ACTS: Style = Style { owner: owner(), token: 466 };
/// A confirmation sheet (client/root.md, 1.6, The sheet).
pub const CONFIRM_DO: Style = Style { owner: owner(), token: 467 };
/// An uncertain release's choices (client/root.md, 1.6, The sheet).
pub const CONFIRM_CHOICES: Style = Style { owner: owner(), token: 468 };
/// The browser's person menu (client/view-navigation.md, 1).
pub const RAIL_PERSON: Style = Style { owner: owner(), token: 462 };
/// The Accounts tab's sign-out row (client/pages/README.md).
pub const SETTINGS_SIGN_OUT: Style = Style { owner: owner(), token: 463 };

/// The conversation’s call runs and reading position (client/pages/README.md).
pub const WORK_RUN: Style = Style { owner: owner(), token: 470 };

/// The conversation’s call runs and reading position (client/pages/README.md).
pub const WORK_RUNNING: Style = Style { owner: owner(), token: 471 };

/// The conversation’s call runs and reading position (client/pages/README.md).
pub const WORK_FAILED: Style = Style { owner: owner(), token: 472 };

/// The conversation’s call runs and reading position (client/pages/README.md).
pub const WORK_CALLS: Style = Style { owner: owner(), token: 473 };

/// The conversation’s call runs and reading position (client/pages/README.md).
pub const WORK_OUT: Style = Style { owner: owner(), token: 474 };

/// The conversation’s call runs and reading position (client/pages/README.md).
pub const LATEST: Style = Style { owner: owner(), token: 475 };

/// The conversation’s call runs and reading position (client/pages/README.md).
pub const THREAD_LOADING: Style = Style { owner: owner(), token: 476 };

/// Severity's three bars (temper/docs/design/client/pages/home.md, 1, Findings, drawn).
pub const SEVERITY: Style = Style { owner: owner(), token: 477 };
/// One filled bar (temper/docs/design/client/pages/home.md, 1, Findings, drawn).
pub const SEVERITY_LOW: Style = Style { owner: owner(), token: 478 };
/// Two filled bars (temper/docs/design/client/pages/home.md, 1, Findings, drawn).
pub const SEVERITY_MEDIUM: Style = Style { owner: owner(), token: 479 };
/// Three filled bars (temper/docs/design/client/pages/home.md, 1, Findings, drawn).
pub const SEVERITY_HIGH: Style = Style { owner: owner(), token: 480 };
/// A chip on low severity's ground (temper/docs/design/client/pages/home.md, 1, Findings, drawn).
pub const CHIP_LOW: Style = Style { owner: owner(), token: 481 };
/// A chip on medium severity's ground (temper/docs/design/client/pages/home.md, 1, Findings, drawn).
pub const CHIP_MEDIUM: Style = Style { owner: owner(), token: 482 };
/// A chip on high severity's ground (temper/docs/design/client/pages/home.md, 1, Findings, drawn).
pub const CHIP_HIGH: Style = Style { owner: owner(), token: 483 };

/// Ready’s model line (client/pages/README.md, The try).
pub const WELCOME_STATUS_WHY: Style = Style { owner: owner(), token: 516 };
/// Ready’s model controls (client/pages/README.md, The try).
pub const WELCOME_STATUS_ACTS: Style = Style { owner: owner(), token: 517 };
/// Model's trial after its usage limit has passed (temper/docs/design/domain/trial.md, 6.1).
pub const TRIAL_LIMIT_PASSED: Style = Style { owner: owner(), token: 862 };

/// Public pages (temper/docs/design/client/web/public.md, 3).
pub const PUBLIC_PAGE: Style = Style { owner: owner(), token: 518 };
/// Public pages (temper/docs/design/client/web/public.md, 3).
pub const PUBLIC_INTRO: Style = Style { owner: owner(), token: 519 };
/// Public pages (temper/docs/design/client/web/public.md, 3).
pub const PUBLIC_LEDE: Style = Style { owner: owner(), token: 520 };
/// Public pages (temper/docs/design/client/web/public.md, 3).
pub const PUBLIC_ROWS: Style = Style { owner: owner(), token: 521 };
/// Public pages (temper/docs/design/client/web/public.md, 3).
pub const PUBLIC_ROW: Style = Style { owner: owner(), token: 522 };
/// Public pages (temper/docs/design/client/web/public.md, 3).
pub const PUBLIC_LINE: Style = Style { owner: owner(), token: 523 };
/// Public pages (temper/docs/design/client/web/public.md, 3).
pub const PUBLIC_FACTS: Style = Style { owner: owner(), token: 524 };
/// Public pages (temper/docs/design/client/web/public.md, 3).
pub const PUBLIC_SECTION: Style = Style { owner: owner(), token: 525 };

/// Connect pages (client/web/look.md).
pub const CONNECT: Style = Style { owner: owner(), token: 526 };
/// Connect pages (client/web/look.md).
pub const CONNECT_CARDS: Style = Style { owner: owner(), token: 527 };
/// Connect pages (client/web/look.md).
pub const CONNECT_CARD: Style = Style { owner: owner(), token: 528 };
/// Connect pages (client/web/look.md).
pub const CONNECT_DEFAULT: Style = Style { owner: owner(), token: 529 };
/// Connect pages (client/web/look.md).
pub const CONNECT_MUTED: Style = Style { owner: owner(), token: 530 };
/// Connect pages (client/web/look.md).
pub const CONNECT_YES: Style = Style { owner: owner(), token: 531 };
/// Connect pages (client/web/look.md).
pub const CONNECT_ACTS: Style = Style { owner: owner(), token: 532 };
/// Connect pages (client/web/look.md).
pub const CONNECT_PRIMARY: Style = Style { owner: owner(), token: 533 };
/// Connect pages (client/web/look.md).
pub const CONNECT_SECONDARY: Style = Style { owner: owner(), token: 534 };
/// Connect pages (client/web/look.md).
pub const CONNECT_QUIET: Style = Style { owner: owner(), token: 535 };
/// Connect pages (client/web/look.md).
pub const CONNECT_MORE: Style = Style { owner: owner(), token: 536 };
/// Connect pages (client/web/look.md).
pub const CONNECT_ROWS: Style = Style { owner: owner(), token: 537 };
/// Connect pages (client/web/look.md).
pub const CONNECT_ROW: Style = Style { owner: owner(), token: 538 };
/// Connect pages (client/web/look.md).
pub const CONNECT_PANEL: Style = Style { owner: owner(), token: 539 };
/// Connect pages (client/web/look.md).
pub const CONNECT_PAIR: Style = Style { owner: owner(), token: 540 };
/// Connect pages (client/web/look.md).
pub const CONNECT_ONE: Style = Style { owner: owner(), token: 541 };
/// Connect pages (client/web/look.md).
pub const CONNECT_TITLE: Style = Style { owner: owner(), token: 542 };
/// Connect pages (client/web/look.md).
pub const CONNECT_CMD: Style = Style { owner: owner(), token: 543 };
/// Connect pages (client/web/look.md).
pub const CONNECT_WAITING: Style = Style { owner: owner(), token: 544 };
/// Connect pages (client/web/look.md).
pub const CONNECT_HOW: Style = Style { owner: owner(), token: 545 };
/// Connect pages (client/web/look.md).
pub const CONNECT_STEPS: Style = Style { owner: owner(), token: 546 };
/// Connect pages (client/web/look.md).
pub const CONNECT_LIVE: Style = Style { owner: owner(), token: 547 };
/// Connect pages (client/web/look.md).
pub const CONNECT_LATER: Style = Style { owner: owner(), token: 548 };
/// Connect pages (client/web/look.md).
pub const CONNECT_EMPTY: Style = Style { owner: owner(), token: 549 };
/// Connect pages (client/web/look.md).
pub const CONNECT_CONFIRM: Style = Style { owner: owner(), token: 550 };
/// Connect pages (client/web/look.md).
pub const CONNECT_LIST: Style = Style { owner: owner(), token: 551 };
/// Connect pages (client/web/look.md).
pub const CONNECT_BOUNDED: Style = Style { owner: owner(), token: 552 };
/// Connect pages (client/web/look.md).
pub const CONNECT_NONE: Style = Style { owner: owner(), token: 553 };
/// Connect pages (client/web/look.md).
pub const CONNECT_COUNT: Style = Style { owner: owner(), token: 554 };
/// Connect pages (client/web/look.md).
pub const CONNECT_SHEET: Style = Style { owner: owner(), token: 555 };
/// Connect pages (client/web/look.md).
pub const CONNECT_SHEET_HEAD: Style = Style { owner: owner(), token: 556 };
/// Connect pages (client/web/look.md).
pub const CONNECT_SHEET_BODY: Style = Style { owner: owner(), token: 557 };
/// Connect pages (client/web/look.md).
pub const CONNECT_SHEET_FOOT: Style = Style { owner: owner(), token: 558 };
/// Connect pages (client/web/look.md).
pub const CONNECT_SOURCE: Style = Style { owner: owner(), token: 559 };
/// Connect pages (client/web/look.md).
pub const CONNECT_SOURCES: Style = Style { owner: owner(), token: 560 };
/// Connect pages (client/web/look.md).
pub const CONNECT_SAYS: Style = Style { owner: owner(), token: 561 };
/// Connect pages (client/web/look.md).
pub const CONNECT_ADDRESSES: Style = Style { owner: owner(), token: 562 };
/// Connect pages (client/web/look.md).
pub const CONNECT_ALERTS: Style = Style { owner: owner(), token: 563 };
/// Connect pages (client/web/look.md).
pub const CONNECT_FAILED: Style = Style { owner: owner(), token: 564 };
/// Connect pages (client/web/look.md).
pub const CONNECT_REPOS: Style = Style { owner: owner(), token: 565 };
/// Model picker at the composer (client/pages/README.md).
pub const FOOT_ROW: Style = Style { owner: owner(), token: 566 };
pub const MODEL: Style = Style { owner: owner(), token: 567 };
pub const MODEL_FIXED: Style = Style { owner: owner(), token: 568 };
pub const MODEL_MENU: Style = Style { owner: owner(), token: 569 };
pub const MODEL_TAG: Style = Style { owner: owner(), token: 570 };
pub const MODEL_FROM: Style = Style { owner: owner(), token: 571 };
pub const MODEL_NOTE: Style = Style { owner: owner(), token: 572 };
pub const MODEL_EFFORT: Style = Style { owner: owner(), token: 573 };
pub const MODEL_ALL: Style = Style { owner: owner(), token: 574 };
pub const MODEL_BACK: Style = Style { owner: owner(), token: 575 };
pub const MODEL_FIND: Style = Style { owner: owner(), token: 576 };
pub const MODEL_LONG: Style = Style { owner: owner(), token: 577 };

/// Models source line (temper/docs/design/client/pages/README.md, The `Models` tab).
pub const MODELS_SOURCE: Style = Style { owner: owner(), token: 578 };
/// Models link to Ask temper (temper/docs/design/client/pages/README.md, The `Models` tab).
pub const MODELS_ASK: Style = Style { owner: owner(), token: 579 };
/// Add a model by name (temper/docs/design/client/pages/README.md).
pub const MODELS_ADD: Style = Style { owner: owner(), token: 580 };

/// A chat's terminal (temper/docs/design/client/web/look.md).
pub const TERMINAL: Style = Style { owner: owner(), token: 581 };
pub const TERMINAL_LIGHT: Style = Style { owner: owner(), token: 582 };
pub const TERMINAL_PLEX: Style = Style { owner: owner(), token: 583 };
pub const TERMINAL_TOP: Style = Style { owner: owner(), token: 584 };
pub const TERMINAL_WHERE: Style = Style { owner: owner(), token: 585 };
pub const TERMINAL_STAR: Style = Style { owner: owner(), token: 586 };
pub const TERMINAL_PLACE: Style = Style { owner: owner(), token: 587 };
pub const TERMINAL_SEP: Style = Style { owner: owner(), token: 588 };
pub const TERMINAL_TASK: Style = Style { owner: owner(), token: 589 };
pub const TERMINAL_ACTS: Style = Style { owner: owner(), token: 590 };
pub const TERMINAL_BTN: Style = Style { owner: owner(), token: 591 };
pub const TERMINAL_RUN: Style = Style { owner: owner(), token: 592 };
pub const TERMINAL_LINE: Style = Style { owner: owner(), token: 593 };
pub const TERMINAL_HINT: Style = Style { owner: owner(), token: 594 };
pub const TERMINAL_HEAD: Style = Style { owner: owner(), token: 595 };
pub const TERMINAL_NOTE: Style = Style { owner: owner(), token: 596 };
pub const TERMINAL_DISMISS: Style = Style { owner: owner(), token: 598 };
pub const TERMINAL_CHOICES: Style = Style { owner: owner(), token: 599 };

pub const TERMINAL_CARD: Style = Style { owner: owner(), token: 600 };
pub const TERMINAL_CARD_LINE: Style = Style { owner: owner(), token: 601 };
pub const TERMINAL_DETAILS: Style = Style { owner: owner(), token: 602 };

/// Outside a project (temper/docs/design/client/view.md, 1; temper/docs/design/client/web/look.md).
pub const TOP: Style = Style { owner: owner(), token: 500 };
/// Outside a project (temper/docs/design/client/view.md, 1; temper/docs/design/client/web/look.md).
pub const TOP_END: Style = Style { owner: owner(), token: 501 };
/// Outside a project (temper/docs/design/client/view.md, 1; temper/docs/design/client/web/look.md).
pub const OUTSIDE: Style = Style { owner: owner(), token: 502 };
/// Outside a project (temper/docs/design/client/view.md, 1; temper/docs/design/client/web/look.md).
pub const OUTSIDE_PRIMARY: Style = Style { owner: owner(), token: 503 };
/// Outside a project (temper/docs/design/client/view.md, 1; temper/docs/design/client/web/look.md).
pub const OUTSIDE_SECONDARY: Style = Style { owner: owner(), token: 504 };
/// Outside a project (temper/docs/design/client/view.md, 1; temper/docs/design/client/web/look.md).
pub const OUTSIDE_ACTS: Style = Style { owner: owner(), token: 505 };
/// Outside a project (temper/docs/design/client/view.md, 1; temper/docs/design/client/web/look.md).
pub const OUTSIDE_QUIET: Style = Style { owner: owner(), token: 506 };
/// Outside a project (temper/docs/design/client/view.md, 1; temper/docs/design/client/web/look.md).
pub const APPROVE_FIELD: Style = Style { owner: owner(), token: 507 };

pub const APPROVE: Style = Style { owner: owner(), token: 603 };
pub const APPROVE_CODE: Style = Style { owner: owner(), token: 604 };
pub const APPROVE_ASKED: Style = Style { owner: owner(), token: 605 };

// Path marks (temper/docs/design/client/pages/chat/conversation.md, 3).
pub const WAYS_BASE: Style = Style { owner: owner(), token: 609 };
pub const WAYS_AUTH: Style = Style { owner: owner(), token: 610 };
pub const WAYS_PERSON: Style = Style { owner: owner(), token: 611 };
pub const WAYS_AGENT: Style = Style { owner: owner(), token: 612 };
pub const WAYS_CODE: Style = Style { owner: owner(), token: 613 };
pub const WAYS_MAIN: Style = Style { owner: owner(), token: 614 };
pub const WAYS_WORDS: Style = Style { owner: owner(), token: 615 };

/// Reply views (temper/docs/design/client/pages/chat/conversation.md, 3).
pub const VIEW: Style = Style { owner: owner(), token: 616 };
pub const VIEW_MUTED: Style = Style { owner: owner(), token: 617 };
pub const VIEW_CARD: Style = Style { owner: owner(), token: 618 };

/// Path layout and presses (temper/docs/design/client/pages/chat/conversation.md, 3).
pub const WAYS_PATH: Style = Style { owner: owner(), token: 619 };
pub const WAYS_LANDING: Style = Style { owner: owner(), token: 625 };
pub const WAYS_END: Style = Style { owner: owner(), token: 626 };

/// How work runs (temper/docs/design/client/web/look.md).
pub const HOW_WIDE: Style = Style { owner: owner(), token: 676 };
pub const HOW_WAY: Style = Style { owner: owner(), token: 677 };
pub const HOW_ROW: Style = Style { owner: owner(), token: 687 };
pub const HOW_REACHES: Style = Style { owner: owner(), token: 681 };
pub const HOW_REACH: Style = Style { owner: owner(), token: 682 };
pub const HOW_WHO_AGENT: Style = Style { owner: owner(), token: 683 };
pub const HOW_WHO_PERSON: Style = Style { owner: owner(), token: 684 };
pub const HOW_REACH_NOTE: Style = Style { owner: owner(), token: 685 };
pub const HOW_FILE: Style = Style { owner: owner(), token: 863 };
pub const HOW_ADD: Style = Style { owner: owner(), token: 736 };
pub const HOW_RULES: Style = Style { owner: owner(), token: 737 };
pub const HOW_TABLE: Style = Style { owner: owner(), token: 738 };
pub const HOW_PATHS: Style = Style { owner: owner(), token: 739 };
pub const HOW_RULES_NOTE: Style = Style { owner: owner(), token: 740 };
pub const HOW_EMPTY: Style = Style { owner: owner(), token: 741 };
/// Needs you's list, reply and project identity (client/pages/README.md).
pub const NEED_ROW: Style = Style { owner: owner(), token: 691 };
pub const NEED_TELL: Style = Style { owner: owner(), token: 692 };
pub const CHIP: Style = Style { owner: owner(), token: 694 };

/// Home on All projects and its phone form (client/pages/README.md).
pub const NEED_CARD: Style = Style { owner: owner(), token: 695 };
pub const NEED_FROM: Style = Style { owner: owner(), token: 696 };
pub const NEED_ACTS: Style = Style { owner: owner(), token: 697 };
pub const NEED_MORE: Style = Style { owner: owner(), token: 698 };
pub const CHIP_GOOD: Style = Style { owner: owner(), token: 699 };
pub const CHIP_SIGNAL: Style = Style { owner: owner(), token: 700 };
pub const DECIDED_HEAD: Style = Style { owner: owner(), token: 701 };
pub const HOME_PHONE: Style = Style { owner: owner(), token: 702 };
pub const HOME_WIDE: Style = Style { owner: owner(), token: 703 };

/// The wide Homes' question field (client/pages/README.md).
pub const ASK_LINE: Style = Style { owner: owner(), token: 704 };
/// Team’s column and people (temper/docs/design/client/web/look.md, Team’s look).
pub const TEAM: Style = Style { owner: owner(), token: 715 };
pub const TEAM_INTRO: Style = Style { owner: owner(), token: 716 };
pub const TEAM_PEOPLE: Style = Style { owner: owner(), token: 717 };
pub const TEAM_PERSON: Style = Style { owner: owner(), token: 718 };
pub const TEAM_ROLE: Style = Style { owner: owner(), token: 719 };
pub const TEAM_LINE: Style = Style { owner: owner(), token: 720 };
pub const TEAM_SHARED: Style = Style { owner: owner(), token: 729 };

/// Path marks and fades (temper/docs/design/client/pages/chat/conversation.md, 3).
pub const WAYS_MAYBE: Style = Style { owner: owner(), token: 705 };
pub const WAYS_WHY: Style = Style { owner: owner(), token: 706 };
pub const WAYS_RISE_PERSON: Style = Style { owner: owner(), token: 707 };
pub const WAYS_RISE_AGENT: Style = Style { owner: owner(), token: 708 };
pub const WAYS_FADE_PERSON: Style = Style { owner: owner(), token: 709 };
pub const WAYS_FADE_PERSON_FAINT: Style = Style { owner: owner(), token: 710 };
pub const WAYS_FADE_AGENT: Style = Style { owner: owner(), token: 711 };
pub const WAYS_FADE_AGENT_FAINT: Style = Style { owner: owner(), token: 712 };
pub const WAYS_FADE_BASE: Style = Style { owner: owner(), token: 713 };
pub const WAYS_KIND_MAYBE: Style = Style { owner: owner(), token: 714 };

/// The phone's Ask tab (temper/docs/design/client/view-navigation.md, 1).
pub const TABBAR_ASK: Style = Style { owner: owner(), token: 723 };

/// Only you's region (temper/docs/design/client/pages/README.md, Only you).
pub const ONLY: Style = Style { owner: owner(), token: 726 };
/// An Only you item (temper/docs/design/client/pages/README.md, Only you).
pub const ONLY_ITEM: Style = Style { owner: owner(), token: 727 };
/// An Only you question (temper/docs/design/client/pages/README.md, Only you).
pub const ONLY_Q: Style = Style { owner: owner(), token: 728 };

/// An approval's size (temper/docs/design/client/forge/README.md, 4.1).
pub const CHIPS: Style = Style { owner: owner(), token: 730 };
pub const SIZE_FILES: Style = Style { owner: owner(), token: 731 };

pub const HOW_FOLLOWS: Style = Style { owner: owner(), token: 732 };
pub const HOW_FOLLOW: Style = Style { owner: owner(), token: 733 };
pub const HOW_CHIPS: Style = Style { owner: owner(), token: 734 };
pub const HOW_WHO_CODE: Style = Style { owner: owner(), token: 735 };
/// A relation chip with no actor mark (client/pages/home.md, 1).
pub const HOW_WHO_NONE: Style = Style { owner: owner(), token: 742 };

/// Standing roles and their card (client/pages/team.md, 1).
pub const TEAM_ROWS: Style = Style { owner: owner(), token: 743 };
pub const TEAM_ROW: Style = Style { owner: owner(), token: 744 };
pub const TEAM_CARD: Style = Style { owner: owner(), token: 745 };
pub const TEAM_HEAD: Style = Style { owner: owner(), token: 746 };
pub const TEAM_ACTS: Style = Style { owner: owner(), token: 747 };
pub const TEAM_COLUMNS: Style = Style { owner: owner(), token: 748 };
pub const TEAM_LEFT: Style = Style { owner: owner(), token: 749 };
pub const TEAM_RIGHT: Style = Style { owner: owner(), token: 750 };
pub const TEAM_NOW: Style = Style { owner: owner(), token: 751 };
pub const TEAM_KICKER: Style = Style { owner: owner(), token: 752 };

pub const TEAM_RULES: Style = Style { owner: owner(), token: 753 };
pub const TEAM_WAKES: Style = Style { owner: owner(), token: 754 };
pub const TEAM_WAKE_ROW: Style = Style { owner: owner(), token: 755 };
pub const TEAM_WAKE_CLASS: Style = Style { owner: owner(), token: 756 };
pub const TEAM_SESSIONS: Style = Style { owner: owner(), token: 757 };
pub const TEAM_SESSION: Style = Style { owner: owner(), token: 758 };
pub const TEAM_SESSION_TIME: Style = Style { owner: owner(), token: 759 };
pub const TEAM_SESSION_COST: Style = Style { owner: owner(), token: 760 };
pub const TEAM_SESSION_CLOSING: Style = Style { owner: owner(), token: 761 };
pub const TEAM_REPORT: Style = Style { owner: owner(), token: 762 };
/// Areas and their routing holder (client/pages/team.md, 1).
pub const TEAM_AREAS: Style = Style { owner: owner(), token: 763 };
pub const TEAM_ROUTING: Style = Style { owner: owner(), token: 764 };
pub const TEAM_TALK: Style = Style { owner: owner(), token: 765 };

/// A chat's stable status and empty pane (client/web/look.md, A chat's status line and A chat's document).
pub const STATUS_LINE: Style = Style { owner: owner(), token: 767 };
pub const STATUS_STAR: Style = Style { owner: owner(), token: 768 };
pub const STATUS_TITLE: Style = Style { owner: owner(), token: 1214 };
pub const STATUS_WORKING: Style = Style { owner: owner(), token: 769 };
pub const DOC_ACTS: Style = Style { owner: owner(), token: 770 };
pub const DOC_WRITE_UP: Style = Style { owner: owner(), token: 771 };
/// Tell temper (temper/docs/design/client/pages/needs-you-tell.md, 1).
pub const TELL: Style = Style { owner: owner(), token: 772 };
pub const TELL_PAGE: Style = Style { owner: owner(), token: 773 };
pub const TELL_TOP: Style = Style { owner: owner(), token: 774 };
pub const TELL_HEAD: Style = Style { owner: owner(), token: 775 };
pub const TELL_CARD: Style = Style { owner: owner(), token: 776 };
pub const TELL_FIELD: Style = Style { owner: owner(), token: 777 };
pub const TELL_META: Style = Style { owner: owner(), token: 778 };
pub const TELL_ACTS: Style = Style { owner: owner(), token: 779 };
pub const TELL_LINK: Style = Style { owner: owner(), token: 780 };
pub const TELL_CONTEXT: Style = Style { owner: owner(), token: 781 };
pub const TELL_FOOT: Style = Style { owner: owner(), token: 1171 };

/// A finding list on Home.
pub const FINDING_ROWS: Style = Style { owner: owner(), token: 487 };
/// A finding row’s kind and age.
pub const FINDING_WHEN: Style = Style { owner: owner(), token: 488 };
// A project Home after To begin (temper/docs/design/client/pages/home.md, 1.1).
pub const HOME_TOP_LINE: Style = Style { owner: owner(), token: 873 };
pub const HOME_TOP_STATES: Style = Style { owner: owner(), token: 874 };
pub const HOME_SWITCH: Style = Style { owner: owner(), token: 875 };
pub const HOME_HIDDEN: Style = Style { owner: owner(), token: 876 };
pub const HOME_REFRESH: Style = Style { owner: owner(), token: 877 };
pub const HOME_AREA: Style = Style { owner: owner(), token: 878 };
pub const HOME_BRIEF: Style = Style { owner: owner(), token: 879 };
pub const HOME_POINTS: Style = Style { owner: owner(), token: 880 };
pub const HOME_POINT_LANDED: Style = Style { owner: owner(), token: 1215 };
pub const HOME_POINT_MOVING: Style = Style { owner: owner(), token: 1216 };
pub const HOME_POINT_TROUBLE: Style = Style { owner: owner(), token: 1217 };
pub const HOME_POINT_NEEDS: Style = Style { owner: owner(), token: 1218 };
pub const HOME_TILES: Style = Style { owner: owner(), token: 881 };
pub const HOME_TILE_LABEL: Style = Style { owner: owner(), token: 890 };
pub const HOME_TILE_NUMBER: Style = Style { owner: owner(), token: 891 };
pub const HOME_TILE_LANDED_NUMBER: Style = Style { owner: owner(), token: 915 };
pub const HOME_TILE_FOOT: Style = Style { owner: owner(), token: 892 };
pub const HOME_TILE_LINE: Style = Style { owner: owner(), token: 893 };
pub const HOME_TILE_RED: Style = Style { owner: owner(), token: 894 };
pub const HOME_TILE_HOURS: Style = Style { owner: owner(), token: 895 };
pub const HOME_TILE_HOUR: Style = Style { owner: owner(), token: 896 };
pub const HOME_TILE_AFTER_READ: Style = Style { owner: owner(), token: 897 };
pub const HOME_TILE_RUNNING: Style = Style { owner: owner(), token: 898 };
pub const HOME_TILE_TASKS_FOOT: Style = Style { owner: owner(), token: 899 };
pub const HOME_TILE_TASKS_SUFFIX: Style = Style { owner: owner(), token: 916 };
pub const HOME_TILE_WIDE_ONLY: Style = Style { owner: owner(), token: 905 };
pub const HOME_TILE_NARROW_ONLY: Style = Style { owner: owner(), token: 906 };
pub const HOME_TILE_KIND: Style = Style { owner: owner(), token: 907 };
pub const HOME_TILE_KIND_MARKS: [Style; 5] = [
    Style { owner: owner(), token: 908 },
    Style { owner: owner(), token: 909 },
    Style { owner: owner(), token: 910 },
    Style { owner: owner(), token: 911 },
    Style { owner: owner(), token: 912 },
];
pub const HOME_TILE_FADED: Style = Style { owner: owner(), token: 913 };
pub const HOME_TILE_BRANCH_CLIP: Style = Style { owner: owner(), token: 914 };
pub const HOME_TILE_WORK_LINES: Style = Style { owner: owner(), token: 917 };
pub const HOME_TILE_BRANCH: Style = Style { owner: owner(), token: 918 };
pub const HOME_TILE_CAPTION: Style = Style { owner: owner(), token: 919 };
pub const HOME_TILE_WORK_ACCENT: Style = Style { owner: owner(), token: 923 };
pub const HOME_TILE_WORK_STATE: Style = Style { owner: owner(), token: 924 };
pub const HOME_TILE_WORK_SIGNAL: Style = Style { owner: owner(), token: 925 };
pub const HOME_TILE_WORK_REPAIRING: Style = Style { owner: owner(), token: 926 };
pub const HOME_TILE_WORK_LANDING: Style = Style { owner: owner(), token: 927 };
pub const HOME_TILE_WORK_MOVING: Style = Style { owner: owner(), token: 928 };
pub const HOME_TILE_WORK_MUTED: Style = Style { owner: owner(), token: 929 };
pub const HOME_TILE_TASK_PHASES: Style = Style { owner: owner(), token: 930 };
pub const HOME_TILE_TASK_IDLE: Style = Style { owner: owner(), token: 931 };
pub const HOME_TILE_TASK_QUEUED: Style = Style { owner: owner(), token: 932 };
pub const HOME_TILE_TASK_WAITING: Style = Style { owner: owner(), token: 933 };
pub const HOME_TILE_TASK_CLOSING: Style = Style { owner: owner(), token: 934 };
pub const HOME_TILE_TASK_STUCK: Style = Style { owner: owner(), token: 935 };
pub const HOME_TILE_TASK_PAUSED: Style = Style { owner: owner(), token: 936 };
pub const HOME_LIST: Style = Style { owner: owner(), token: 882 };
pub const HOME_PROGRESS: Style = Style { owner: owner(), token: 883 };
pub const HOME_PROGRESS_ROWS: Style = Style { owner: owner(), token: 855 };
pub const HOME_PURPOSE: Style = Style { owner: owner(), token: 856 };
pub const HOME_PURPOSE_LINE: Style = Style { owner: owner(), token: 857 };
pub const HOME_PURPOSE_CARET: Style = Style { owner: owner(), token: 858 };
pub const HOME_PURPOSE_NAME: Style = Style { owner: owner(), token: 859 };
pub const HOME_PURPOSE_PIECES: Style = Style { owner: owner(), token: 871 };
pub const HOME_PROGRESS_NOTE: Style = Style { owner: owner(), token: 870 };
pub const HOME_TILE: Style = Style { owner: owner(), token: 884 };
pub const HOME_EMPTY_ROW: Style = Style { owner: owner(), token: 885 };
// Home while its brief is written (temper/docs/design/client/pages/home-writing.md, 1).
pub const HOME_PALE: Style = Style { owner: owner(), token: 900 };
pub const HOME_PALE_ROW: Style = Style { owner: owner(), token: 901 };
pub const HOME_WRITING: Style = Style { owner: owner(), token: 902 };
pub const HOME_SPINNER: Style = Style { owner: owner(), token: 903 };
pub const HOME_WRITING_TIME: Style = Style { owner: owner(), token: 904 };
pub const HOME_COMPACT: Style = Style { owner: owner(), token: 820 };
pub const HOME_DECIDED: Style = Style { owner: owner(), token: 814 };
/// Home’s remaining cards.
pub const HOME_MORE: Style = Style { owner: owner(), token: 489 };
/// A group's question, rows and context (client/pages/home.md, 1).
pub const GROUP_CONTEXT: Style = Style { owner: owner(), token: 790 };
pub const GROUP_CARD: Style = Style { owner: owner(), token: 791 };
pub const FINDING_TITLE: Style = Style { owner: owner(), token: 792 };

// Tasks list and detail (temper/docs/design/client/pages/tasks.md, 2–3).
pub const TASKS_PAGE: Style = Style { owner: owner(), token: 937 };
pub const TASKS_ROW: Style = Style { owner: owner(), token: 938 };
pub const TASKS_KIND: Style = Style { owner: owner(), token: 940 };
pub const TASKS_AGE: Style = Style { owner: owner(), token: 941 };
pub const TASKS_WHY: Style = Style { owner: owner(), token: 942 };
pub const TASKS_UNTITLED: Style = Style { owner: owner(), token: 943 };
pub const TASKS_SIGNAL: Style = Style { owner: owner(), token: 944 };
pub const TASKS_FACT: Style = Style { owner: owner(), token: 950 };
pub const TASKS_FACT_LABEL: Style = Style { owner: owner(), token: 951 };
pub const TASKS_CALL: Style = Style { owner: owner(), token: 953 };
pub const TASKS_CALL_INPUT: Style = Style { owner: owner(), token: 954 };
pub const TASKS_CALL_OUTCOME: Style = Style { owner: owner(), token: 955 };
pub const TASKS_TITLE: Style = Style { owner: owner(), token: 957 };
pub const TASKS_RESULT: Style = Style { owner: owner(), token: 958 };
pub const TASKS_KNOB: Style = Style { owner: owner(), token: 960 };
pub const TASKS_KNOB_LABEL: Style = Style { owner: owner(), token: 961 };
pub const TASKS_KIND_NAME: Style = Style { owner: owner(), token: 962 };
pub const TASKS_ROW_WORDS: Style = Style { owner: owner(), token: 963 };
pub const TASKS_PHASE: Style = Style { owner: owner(), token: 964 };
pub const TASKS_ROW_RUNNING: Style = Style { owner: owner(), token: 965 };
pub const TASKS_TURN: Style = Style { owner: owner(), token: 970 };
pub const TASKS_TURN_CLOCK: Style = Style { owner: owner(), token: 971 };
pub const TASKS_TURN_BODY: Style = Style { owner: owner(), token: 972 };
pub const TASKS_TURN_INPUT: Style = Style { owner: owner(), token: 973 };
pub const TASKS_TURN_INPUT_WHOLE: Style = Style { owner: owner(), token: 974 };
pub const TASKS_TURN_WORDS: Style = Style { owner: owner(), token: 975 };
pub const TASKS_TURN_THINKING: Style = Style { owner: owner(), token: 976 };
pub const TASKS_RUN: Style = Style { owner: owner(), token: 977 };
pub const TASKS_DETAIL: Style = Style { owner: owner(), token: 980 };
pub const TASKS_DETAIL_HEAD: Style = Style { owner: owner(), token: 981 };
pub const TASKS_DETAIL_TITLE: Style = Style { owner: owner(), token: 982 };
pub const TASKS_DETAIL_FACTS: Style = Style { owner: owner(), token: 983 };
pub const TASKS_TRANSCRIPT: Style = Style { owner: owner(), token: 984 };
pub const TASKS_TRANSCRIPT_HEAD: Style = Style { owner: owner(), token: 985 };
pub const TASKS_TRANSCRIPT_TAIL: Style = Style { owner: owner(), token: 986 };
pub const TASKS_DETAIL_BODY: Style = Style { owner: owner(), token: 987 };
pub const TASKS_TRANSCRIPT_SCROLL: Style = Style { owner: owner(), token: 988 };
pub const TASKS_TRANSCRIPT_LATEST: Style = Style { owner: owner(), token: 989 };
pub const TASKS_TRANSCRIPT_BOX: Style = Style { owner: owner(), token: 1043 };

// Job output (temper/docs/design/client/pages/task-output.md, 7).
pub const OUTPUT: Style = Style { owner: owner(), token: 990 };
pub const OUTPUT_PROCESS: Style = Style { owner: owner(), token: 991 };
pub const OUTPUT_LOG: Style = Style { owner: owner(), token: 992 };
pub const OUTPUT_STDERR: Style = Style { owner: owner(), token: 993 };
pub const OUTPUT_GAP: Style = Style { owner: owner(), token: 994 };
pub const OUTPUT_END: Style = Style { owner: owner(), token: 995 };

/// To begin and the terminal-first New chat sheet (client/pages/home-to-begin.md, 1).
pub const RAIL_CHAT: Style = Style { owner: owner(), token: 996 };
pub const NEW_CHAT_SHEET: Style = Style { owner: owner(), token: 997 };
pub const NEW_CHAT_PROMPT: Style = Style { owner: owner(), token: 998 };
pub const NEW_CHAT_FOOT: Style = Style { owner: owner(), token: 999 };
pub const NEW_CHAT_CARET: Style = Style { owner: owner(), token: 1324 };
pub const NEW_CHAT_HINT: Style = Style { owner: owner(), token: 1325 };

pub const DECORATIVE_TEXT: &[Style] = &[PIECE_DOT, NEW_CHAT_CARET];
pub const HOW_OPTIONAL: Style = Style { owner: owner(), token: 1000 };
pub const HOW_KICKER: Style = Style { owner: owner(), token: 1001 };

// The playground timeline and guide (temper/docs/design/client/pages/welcome.md, 2).
pub const PLAYGROUND_GUIDE: Style = Style { owner: owner(), token: 1174 };
pub const PLAYGROUND_TOUR: Style = Style { owner: owner(), token: 1175 };
pub const PLAYGROUND_CLOSE: Style = Style { owner: owner(), token: 1176 };
pub const PLAYGROUND_FOOT: Style = Style { owner: owner(), token: 1178 };
pub const PLAYGROUND_HEAD: Style = Style { owner: owner(), token: 1219 };
pub const PLAYGROUND_MARK: Style = Style { owner: owner(), token: 1220 };
pub const PLAYGROUND_LABEL: Style = Style { owner: owner(), token: 1221 };
pub const PLAYGROUND_TOURS: Style = Style { owner: owner(), token: 1222 };
pub const PLAYGROUND_CARD_PAIR: Style = Style { owner: owner(), token: 1223 };
pub const PLAYGROUND_CARD_MILESTONE: Style = Style { owner: owner(), token: 1224 };
pub const PLAYGROUND_CARD_ICON: Style = Style { owner: owner(), token: 1225 };
pub const PLAYGROUND_CARD_TITLE: Style = Style { owner: owner(), token: 1226 };
pub const PLAYGROUND_CARD_LENGTH: Style = Style { owner: owner(), token: 1227 };
pub const PLAYGROUND_TERMINAL: Style = Style { owner: owner(), token: 1228 };
pub const PLAYGROUND_QUIET: Style = Style { owner: owner(), token: 1229 };
pub const PLAYGROUND_CARD_STARTED: Style = Style { owner: owner(), token: 1230 };
pub const PLAYGROUND_PANEL: Style = Style { owner: owner(), token: 1232 };
pub const PLAYGROUND_PANEL_HEAD: Style = Style { owner: owner(), token: 1233 };
pub const PLAYGROUND_PANEL_MARK: Style = Style { owner: owner(), token: 1234 };
pub const PLAYGROUND_PANEL_NAME: Style = Style { owner: owner(), token: 1235 };
pub const PLAYGROUND_PANEL_WHAT: Style = Style { owner: owner(), token: 1236 };
pub const PLAYGROUND_PANEL_BODY: Style = Style { owner: owner(), token: 1237 };
pub const PLAYGROUND_PANEL_TOURS: Style = Style { owner: owner(), token: 1238 };
pub const PLAYGROUND_TOUR_PAIR: Style = Style { owner: owner(), token: 1239 };
pub const PLAYGROUND_TOUR_MILESTONE: Style = Style { owner: owner(), token: 1240 };
pub const PLAYGROUND_TOUR_HEAD: Style = Style { owner: owner(), token: 1241 };
pub const PLAYGROUND_TOUR_ICON: Style = Style { owner: owner(), token: 1242 };
pub const PLAYGROUND_TOUR_COUNT: Style = Style { owner: owner(), token: 1243 };
pub const PLAYGROUND_STEPS: Style = Style { owner: owner(), token: 1244 };
pub const PLAYGROUND_DONE: Style = Style { owner: owner(), token: 1245 };
pub const PLAYGROUND_AHEAD: Style = Style { owner: owner(), token: 1246 };
pub const PLAYGROUND_YOURS: Style = Style { owner: owner(), token: 1247 };
pub const PLAYGROUND_WORKING: Style = Style { owner: owner(), token: 1248 };
pub const PLAYGROUND_LIVE: Style = Style { owner: owner(), token: 1249 };
pub const PLAYGROUND_FINISHED: Style = Style { owner: owner(), token: 1250 };
pub const PLAYGROUND_NODE: Style = Style { owner: owner(), token: 1251 };
pub const PLAYGROUND_STEP: Style = Style { owner: owner(), token: 1252 };
pub const PLAYGROUND_WAS: Style = Style { owner: owner(), token: 1253 };
pub const PLAYGROUND_GO: Style = Style { owner: owner(), token: 1254 };
pub const PLAYGROUND_LOOK: Style = Style { owner: owner(), token: 1255 };
pub const PLAYGROUND_TERM: Style = Style { owner: owner(), token: 1256 };
pub const PLAYGROUND_HERE: Style = Style { owner: owner(), token: 1257 };
pub const PLAYGROUND_ELAPSED: Style = Style { owner: owner(), token: 1258 };
pub const PLAYGROUND_NEXT: Style = Style { owner: owner(), token: 1259 };
pub const PLAYGROUND_PANEL_FOOT: Style = Style { owner: owner(), token: 1260 };
pub const PLAYGROUND_PANEL_ACTS: Style = Style { owner: owner(), token: 1261 };
pub const PLAYGROUND_BUSY: Style = Style { owner: owner(), token: 1262 };
pub const PLAYGROUND_RESTARTING: Style = Style { owner: owner(), token: 1263 };
pub const PLAYGROUND_BAR: Style = Style { owner: owner(), token: 1264 };
pub const PLAYGROUND_SHEET: Style = Style { owner: owner(), token: 1265 };
pub const PLAYGROUND_COMPACT: Style = Style { owner: owner(), token: 1266 };
pub const PLAYGROUND_GOES: Style = Style { owner: owner(), token: 1302 };
pub const PLAYGROUND_PANEL_TOP: Style = Style { owner: owner(), token: 1303 };
pub const PLAYGROUND_FOLD: Style = Style { owner: owner(), token: 1304 };
pub const PLAYGROUND_FOLDED: Style = Style { owner: owner(), token: 1305 };
pub const PLAYGROUND_MINI: Style = Style { owner: owner(), token: 1306 };
pub const PLAYGROUND_MINI_LIVE: Style = Style { owner: owner(), token: 1307 };
pub const PLAYGROUND_MINI_YOURS: Style = Style { owner: owner(), token: 1308 };
pub const PLAYGROUND_MINI_WORKING: Style = Style { owner: owner(), token: 1309 };
pub const PLAYGROUND_DESKTOP: Style = Style { owner: owner(), token: 1310 };
pub const NEED_FROM_OF: Style = Style { owner: owner(), token: 1311 };
pub const NEED_ASKED_AS: Style = Style { owner: owner(), token: 1312 };
pub const NEED_ASKED_QUOTE: Style = Style { owner: owner(), token: 1313 };

/// Buttons whose names are for accessibility, not visible text.
pub const BUTTON_LABELS: &[Style] = &[
    ASK_EXPLAIN,
    ASK_CONFIGURE,
    PLAYGROUND_CARD_PAIR,
    PLAYGROUND_CARD_MILESTONE,
    PLAYGROUND_PANEL_HEAD,
    PLAYGROUND_FOLD,
    PLAYGROUND_BAR,
    HOW_GALLERY_CARD,
    GALLERY_CLOSE,
    GALLERY_PREV,
    GALLERY_NEXT,
    GALLERY_DOT,
];

// Choosing ways (temper/docs/design/client/web/look-settings.md, 1).
pub const CATALOGUE_LAYOUT: Style = Style { owner: owner(), token: 1020 };
pub const CATALOGUE_TABS: Style = Style { owner: owner(), token: 1021 };
pub const CATALOGUE_TAB: Style = Style { owner: owner(), token: 1022 };
pub const CATALOGUE_MOVE: Style = Style { owner: owner(), token: 1170 };
pub const CATALOGUE_SELECTED: Style = Style { owner: owner(), token: 1023 };
pub const CATALOGUE_PANE: Style = Style { owner: owner(), token: 1024 };
pub const CATALOGUE_MUTED: Style = Style { owner: owner(), token: 1025 };
pub const CATALOGUE_REMOVED: Style = Style { owner: owner(), token: 1026 };
pub const CATALOGUE_PILL: Style = Style { owner: owner(), token: 1027 };
pub const CATALOGUE_LINE: Style = Style { owner: owner(), token: 1028 };
pub const CATALOGUE_PANE_HEAD: Style = Style { owner: owner(), token: 1029 };
pub const CATALOGUE_ACTS: Style = Style { owner: owner(), token: 1030 };
pub const CATALOGUE_QUIET: Style = Style { owner: owner(), token: 1031 };
pub const CATALOGUE_GALLERY: Style = Style { owner: owner(), token: 1033 };
pub const CATALOGUE_GALLERY_ROW: Style = Style { owner: owner(), token: 1034 };
pub const CATALOGUE_NAME: Style = Style { owner: owner(), token: 1035 };
pub const CATALOGUE_FOOT: Style = Style { owner: owner(), token: 1036 };
pub const CATALOGUE_FOOT_ACTS: Style = Style { owner: owner(), token: 1037 };
pub const CATALOGUE_STATUS: Style = Style { owner: owner(), token: 1038 };
pub const CATALOGUE_NOTE: Style = Style { owner: owner(), token: 1039 };
pub const CATALOGUE_GUARD: Style = Style { owner: owner(), token: 1040 };

// The ways rail (temper/docs/design/client/web/look-settings.md, 1).
pub const WAY_RAIL: Style = Style { owner: owner(), token: 1070 };
pub const WAY_RAIL_FIGURE: Style = Style { owner: owner(), token: 1071 };
pub const WAY_RAIL_STOPS: Style = Style { owner: owner(), token: 1072 };
pub const WAY_RAIL_DISCLOSURE: Style = Style { owner: owner(), token: 1073 };
pub const WAY_RAIL_CARD: Style = Style { owner: owner(), token: 1074 };
pub const WAY_RAIL_WHO: Style = Style { owner: owner(), token: 1075 };
pub const WAY_RAIL_LINE: Style = Style { owner: owner(), token: 1076 };
pub const WAY_RAIL_FACTS: Style = Style { owner: owner(), token: 1077 };
pub const WAY_RAIL_KEY: Style = Style { owner: owner(), token: 1078 };
pub const WAY_RAIL_KEY_MODEL: Style = Style { owner: owner(), token: 1079 };
pub const WAY_RAIL_KEY_PERSON: Style = Style { owner: owner(), token: 1080 };
pub const WAY_RAIL_KEY_CODE: Style = Style { owner: owner(), token: 1081 };
pub const WAY_RAIL_HINT: Style = Style { owner: owner(), token: 1082 };
pub const WAY_RAIL_AXIS: Style = Style { owner: owner(), token: 1083 };
pub const WAY_RAIL_AXIS_TOP: Style = Style { owner: owner(), token: 1084 };
pub const WAY_RAIL_ROAD: Style = Style { owner: owner(), token: 1085 };
pub const WAY_RAIL_FADE_TOP: Style = Style { owner: owner(), token: 1086 };
pub const WAY_RAIL_FADE_BASE: Style = Style { owner: owner(), token: 1087 };
pub const WAY_RAIL_BAND: Style = Style { owner: owner(), token: 1088 };
pub const WAY_RAIL_BAND_WORDS: Style = Style { owner: owner(), token: 1089 };
pub const WAY_RAIL_STOP: Style = Style { owner: owner(), token: 1090 };
pub const WAY_RAIL_HIT: Style = Style { owner: owner(), token: 1091 };
pub const WAY_RAIL_MARK: Style = Style { owner: owner(), token: 1092 };
pub const WAY_RAIL_PERSON: Style = Style { owner: owner(), token: 1093 };
pub const WAY_RAIL_MODEL: Style = Style { owner: owner(), token: 1094 };
pub const WAY_RAIL_CODE: Style = Style { owner: owner(), token: 1095 };
pub const WAY_RAIL_NEEDED: Style = Style { owner: owner(), token: 1096 };
pub const WAY_RAIL_BAR: Style = Style { owner: owner(), token: 1097 };
pub const WAY_RAIL_FINAL: Style = Style { owner: owner(), token: 1098 };
pub const WAY_RAIL_WORDS: Style = Style { owner: owner(), token: 1099 };
pub const WAY_RAIL_OVER: Style = Style { owner: owner(), token: 1100 };
pub const WAY_RAIL_GATHER: Style = Style { owner: owner(), token: 1101 };
pub const WAY_RAIL_MANY: Style = Style { owner: owner(), token: 1102 };
pub const WAY_RAIL_JOIN_BUILDS: Style = Style { owner: owner(), token: 1103 };
pub const WAY_RAIL_JOIN_GOALS: Style = Style { owner: owner(), token: 1104 };
pub const WAY_RAIL_MANY_GATHERED: Style = Style { owner: owner(), token: 1105 };
pub const WAY_RAIL_JOIN_BUILDS_GATHERED: Style = Style { owner: owner(), token: 1106 };

// Work’s compact In flight lines (temper/docs/design/client/pages/work.md, 1).
pub const FLIGHT_ROWS: Style = Style { owner: owner(), token: 1130 };
pub const FLIGHT_LINE: Style = Style { owner: owner(), token: 1131 };
pub const FLIGHT_TAG: Style = Style { owner: owner(), token: 1132 };
pub const FLIGHT_NAME: Style = Style { owner: owner(), token: 1133 };
pub const FLIGHT_LINK: Style = Style { owner: owner(), token: 1134 };
pub const FLIGHT_REDS: Style = Style { owner: owner(), token: 1135 };
pub const FLIGHT_BAR: Style = Style { owner: owner(), token: 1136 };
pub const FLIGHT_SEGMENTS: Style = Style { owner: owner(), token: 1137 };
pub const FLIGHT_SHARE: Style = Style { owner: owner(), token: 1138 };
pub const FLIGHT_DONE: Style = Style { owner: owner(), token: 1139 };
pub const FLIGHT_LIVE: Style = Style { owner: owner(), token: 1140 };
pub const FLIGHT_WAITING: Style = Style { owner: owner(), token: 1141 };
pub const FLIGHT_REST: Style = Style { owner: owner(), token: 1142 };
pub const FLIGHT_EMPTY: Style = Style { owner: owner(), token: 1212 };
pub const FLIGHT_SWEEP: Style = Style { owner: owner(), token: 1213 };
pub const FLIGHT_COUNT: Style = Style { owner: owner(), token: 1143 };
pub const FLIGHT_STATE: Style = Style { owner: owner(), token: 1144 };
pub const FLIGHT_SIGNAL: Style = Style { owner: owner(), token: 1145 };
pub const FLIGHT_GOOD: Style = Style { owner: owner(), token: 1146 };
pub const FLIGHT_MUTED: Style = Style { owner: owner(), token: 1147 };
pub const FLIGHT_DETAIL: Style = Style { owner: owner(), token: 1148 };
pub const FLIGHT_CHECK: Style = Style { owner: owner(), token: 1152 };
pub const FLIGHT_MARK: Style = Style { owner: owner(), token: 1149 };
pub const WORK_HISTORY: Style = Style { owner: owner(), token: 1150 };
pub const WORK_ENDED_ROWS: Style = Style { owner: owner(), token: 1151 };

pub const WORK_DAY_ROW: Style = Style { owner: owner(), token: 1155 };
pub const WORK_DAY_TIME: Style = Style { owner: owner(), token: 1156 };
pub const WORK_DAY_CHECK: Style = Style { owner: owner(), token: 1157 };
pub const WORK_DAY_TITLE: Style = Style { owner: owner(), token: 1158 };
pub const WORK_DAY_INSIDE: Style = Style { owner: owner(), token: 1159 };
pub const WORK_DAY_COMMIT: Style = Style { owner: owner(), token: 1160 };
pub const WORK_DAY_FOLD: Style = Style { owner: owner(), token: 1161 };

pub const FLIGHT_WAY_1: Style = Style { owner: owner(), token: 1162 };
pub const FLIGHT_WAY_2: Style = Style { owner: owner(), token: 1163 };
pub const FLIGHT_WAY_3: Style = Style { owner: owner(), token: 1164 };
pub const FLIGHT_WAY_4: Style = Style { owner: owner(), token: 1165 };
pub const FLIGHT_WAY_5: Style = Style { owner: owner(), token: 1166 };
pub const FLIGHT_WAY_6: Style = Style { owner: owner(), token: 1167 };
pub const FLIGHT_WAY_OTHER: Style = Style { owner: owner(), token: 1168 };
pub const FLIGHT_RECIPE: Style = Style { owner: owner(), token: 1169 };

// The Work page (temper/docs/design/client/pages/piece.md, 2).
pub const PIECE: Style = Style { owner: owner(), token: 1180 };
pub const PIECE_HEAD: Style = Style { owner: owner(), token: 1181 };
pub const PIECE_TOP: Style = Style { owner: owner(), token: 1182 };
pub const PIECE_TRAIL: Style = Style { owner: owner(), token: 1183 };
pub const PIECE_ACTS: Style = Style { owner: owner(), token: 1184 };
pub const PIECE_TITLE: Style = Style { owner: owner(), token: 1185 };
pub const PIECE_NOW: Style = Style { owner: owner(), token: 1186 };
pub const PIECE_PROGRESS: Style = Style { owner: owner(), token: 1187 };
pub const PIECE_FACTS: Style = Style { owner: owner(), token: 1188 };
pub const PIECE_NEED: Style = Style { owner: owner(), token: 1190 };
pub const PIECE_NEED_KICKER: Style = Style { owner: owner(), token: 1191 };
pub const PIECE_NEED_DOT: Style = Style { owner: owner(), token: 1192 };
pub const PIECE_NEED_ROW: Style = Style { owner: owner(), token: 1193 };
pub const PIECE_NEED_Q: Style = Style { owner: owner(), token: 1194 };
pub const PIECE_ANSWER: Style = Style { owner: owner(), token: 1195 };
pub const PIECE_NEED_WHEN: Style = Style { owner: owner(), token: 1196 };
pub const PIECE_TELL: Style = Style { owner: owner(), token: 1197 };
pub const PIECE_FACT: Style = Style { owner: owner(), token: 1199 };
pub const PIECE_WAY: Style = Style { owner: owner(), token: 1317 };
pub const PIECE_WAY_HEADLINE: Style = Style { owner: owner(), token: 1318 };
pub const PIECE_PULL: Style = Style { owner: owner(), token: 1319 };
pub const PIECE_LIVE: Style = Style { owner: owner(), token: 1320 };
pub const PIECE_KIND: Style = Style { owner: owner(), token: 1321 };
pub const PIECE_WHY: Style = Style { owner: owner(), token: 1322 };
pub const PIECE_WAY_CARD: Style = Style { owner: owner(), token: 1323 };
pub const PIECE_RUN: Style = Style { owner: owner(), token: 1231 };
pub const PIECE_EVENTS: Style = Style { owner: owner(), token: 1201 };
pub const PIECE_DAY: Style = Style { owner: owner(), token: 1202 };
pub const PIECE_EVENT: Style = Style { owner: owner(), token: 1203 };
pub const PIECE_DOT: Style = Style { owner: owner(), token: 1204 };
pub const PIECE_DOT_START: Style = Style { owner: owner(), token: 1205 };
pub const PIECE_DOT_STEP: Style = Style { owner: owner(), token: 1206 };
pub const PIECE_DOT_GOOD: Style = Style { owner: owner(), token: 1207 };
pub const PIECE_DOT_ASK: Style = Style { owner: owner(), token: 1208 };
pub const PIECE_DOT_YOU: Style = Style { owner: owner(), token: 1209 };
pub const PIECE_DOT_RED: Style = Style { owner: owner(), token: 1210 };
pub const PIECE_DOT_ASIDE: Style = Style { owner: owner(), token: 1211 };

pub const NEED_DETAIL: Style = Style { owner: owner(), token: 1010 };
pub const NEED_BOX: Style = Style { owner: owner(), token: 1011 };
pub const NEED_HEAD: Style = Style { owner: owner(), token: 1012 };
pub const NEED_KIND: Style = Style { owner: owner(), token: 1013 };
pub const NEED_ROW_WORDS: Style = Style { owner: owner(), token: 1014 };
pub const NEED_ROW_TITLE: Style = Style { owner: owner(), token: 1015 };
pub const NEED_ROW_SOURCE: Style = Style { owner: owner(), token: 1016 };
pub const NEED_UNREAD: Style = Style { owner: owner(), token: 1017 };
pub const NEED_AGE: Style = Style { owner: owner(), token: 1018 };
pub const NEED_FACT_WIDE: Style = Style { owner: owner(), token: 1019 };
pub const NEED_BODY: Style = Style { owner: owner(), token: 1041 };
pub const NEED_ANSWERED_STATUS: Style = Style { owner: owner(), token: 1042 };

pub const TASKS_QUESTION: Style = Style { owner: owner(), token: 1051 };
pub const TASKS_KIND_OPEN: Style = Style { owner: owner(), token: 1052 };
pub const TASKS_WAITING: Style = Style { owner: owner(), token: 1053 };
pub const TASKS_ANSWER: Style = Style { owner: owner(), token: 1054 };
pub const TASKS_ANSWER_HEAD: Style = Style { owner: owner(), token: 1055 };
pub const TASKS_ANSWER_LABEL: Style = Style { owner: owner(), token: 1056 };
pub const TASKS_ANSWER_WHEN: Style = Style { owner: owner(), token: 1057 };
pub const TASKS_ANSWER_WORDS: Style = Style { owner: owner(), token: 1058 };
pub const TASKS_ASKED: Style = Style { owner: owner(), token: 1059 };
pub const TASKS_OFFERED: Style = Style { owner: owner(), token: 1060 };
pub const TASKS_OFFERED_TAG: Style = Style { owner: owner(), token: 1061 };
pub const TASKS_OFFERED_REC: Style = Style { owner: owner(), token: 1062 };
pub const TASKS_OFFERED_CHOSEN: Style = Style { owner: owner(), token: 1063 };

pub const HOW_OWN: Style = Style { owner: owner(), token: 1267 };
pub const HOW_OWN_WORDS: Style = Style { owner: owner(), token: 1268 };
pub const HOW_OWN_MORE: Style = Style { owner: owner(), token: 1269 };
pub const HOW_GALLERY_DECK: Style = Style { owner: owner(), token: 1270 };
pub const HOW_GALLERY_CARD: Style = Style { owner: owner(), token: 1271 };
pub const HOW_GALLERY_SKETCH: Style = Style { owner: owner(), token: 1272 };
pub const HOW_GALLERY_CARD_WORDS: Style = Style { owner: owner(), token: 1273 };
pub const HOW_GALLERY_CARD_TITLE: Style = Style { owner: owner(), token: 1274 };
pub const HOW_GALLERY_CARD_DETAIL: Style = Style { owner: owner(), token: 1275 };
pub const HOW_GALLERY_CARD_GO: Style = Style { owner: owner(), token: 1276 };
pub const GALLERY: Style = Style { owner: owner(), token: 1277 };
pub const GALLERY_HEAD: Style = Style { owner: owner(), token: 1278 };
pub const GALLERY_KICKER: Style = Style { owner: owner(), token: 1279 };
pub const GALLERY_HEAD_END: Style = Style { owner: owner(), token: 1280 };
pub const GALLERY_COUNT: Style = Style { owner: owner(), token: 1281 };
pub const GALLERY_CLOSE: Style = Style { owner: owner(), token: 1282 };
pub const GALLERY_TRACK: Style = Style { owner: owner(), token: 1283 };
pub const GALLERY_SLIDE: Style = Style { owner: owner(), token: 1284 };
pub const GALLERY_SLIDE_HEAD: Style = Style { owner: owner(), token: 1285 };
pub const GALLERY_NAME: Style = Style { owner: owner(), token: 1286 };
pub const GALLERY_LINE: Style = Style { owner: owner(), token: 1287 };
pub const GALLERY_NONE: Style = Style { owner: owner(), token: 1288 };
pub const GALLERY_FOOT: Style = Style { owner: owner(), token: 1289 };
pub const GALLERY_HINT: Style = Style { owner: owner(), token: 1290 };
pub const GALLERY_NAV: Style = Style { owner: owner(), token: 1291 };
pub const GALLERY_PREV: Style = Style { owner: owner(), token: 1292 };
pub const GALLERY_DOTS: Style = Style { owner: owner(), token: 1293 };
pub const GALLERY_NEXT: Style = Style { owner: owner(), token: 1294 };
pub const HOW_DELETE: Style = Style { owner: owner(), token: 1295 };
pub const HOW_DELETE_WORDS: Style = Style { owner: owner(), token: 1296 };
pub const HOW_DELETE_TITLE: Style = Style { owner: owner(), token: 1297 };
pub const HOW_DELETE_DETAIL: Style = Style { owner: owner(), token: 1298 };
pub const HOW_DELETE_BUTTON: Style = Style { owner: owner(), token: 1299 };
pub const WAY_RAIL_BANDED: Style = Style { owner: owner(), token: 1300 };
pub const GALLERY_DOT: Style = Style { owner: owner(), token: 1301 };

#[cfg(test)]
mod tests {
    #[test]
    #[expect(
        clippy::disallowed_macros,
        clippy::disallowed_methods,
        reason = "the test reads this module's declarations and parses their literal token numbers"
    )]
    fn each_style_declaration_has_its_own_token() {
        use alloc::collections::BTreeMap;
        let mut tokens = BTreeMap::new();
        for statement in include_str!("look.rs").split(';') {
            let Some((head, value)) = statement.rsplit_once('=') else { continue };
            let Some((declaration, ty)) = head.rsplit_once(':') else { continue };
            if ty.trim() != "Style" {
                continue;
            }
            let line = declaration.trim_end().lines().last().expect("style declaration").trim();
            let Some((visibility, name)) = line.split_once("const ") else { continue };
            if !(visibility.is_empty() || visibility.starts_with("pub")) {
                continue;
            }
            let name = name.trim();
            // An alias has no slot of its own. Reject it instead of skipping its declaration.
            let Some((_, token)) = value.split_once("token:") else {
                panic!("style {name} must declare its own token, not an alias");
            };
            let token = token.trim_start().split([',', '}']).next().expect("style token");
            let token = token.trim().parse::<u16>().expect("literal style token");
            assert_eq!(tokens.insert(token, name), None, "duplicate style token {token} on {name}");
        }
        assert!(!tokens.is_empty(), "read style declarations from look.rs");
    }

    #[test]
    fn flight_styles_resolve_to_their_own_class_names() {
        use super::{
            FLIGHT_EMPTY, FLIGHT_RECIPE, FLIGHT_SWEEP, FLIGHT_WAY_1, FLIGHT_WAY_2, FLIGHT_WAY_3, FLIGHT_WAY_4,
            FLIGHT_WAY_5, FLIGHT_WAY_6, FLIGHT_WAY_OTHER, NAMES,
        };
        for (style, name) in [
            (FLIGHT_WAY_1, "temper-flight-way-1"),
            (FLIGHT_WAY_2, "temper-flight-way-2"),
            (FLIGHT_WAY_3, "temper-flight-way-3"),
            (FLIGHT_WAY_4, "temper-flight-way-4"),
            (FLIGHT_WAY_5, "temper-flight-way-5"),
            (FLIGHT_WAY_6, "temper-flight-way-6"),
            (FLIGHT_WAY_OTHER, "temper-flight-way-other"),
            (FLIGHT_RECIPE, "temper-flight-recipe"),
            (FLIGHT_EMPTY, "temper-flight-empty"),
            (FLIGHT_SWEEP, "temper-flight-sweep"),
        ] {
            assert_eq!(NAMES.style(style), Some(name.as_bytes()), "{name}");
        }
    }

    #[test]
    fn homes_facts_and_byline_keep_their_own_style_names() {
        use super::{HOME_BYLINE, HOME_FACTS, NAMES};
        assert_eq!(NAMES.style(HOME_FACTS), Some(b"temper-home-facts".as_slice()));
        assert_eq!(NAMES.style(HOME_BYLINE), Some(b"temper-home-byline".as_slice()));
    }
}
