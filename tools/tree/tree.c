// omabox-tree: one window's accessibility (AT-SPI) tree as compact text, for `omabox tree` (#178).
//
//   omabox-tree --pid PID [--title TITLE] [--size WxH] [--twins N] [--peers "WxH[*]..." [--active yes|no]] [--find TEXT]
//               [--json | --past] [--all]
//   omabox-tree --pid PID --layer --size WxH [--offset X,Y] [--active yes|no] [--find TEXT] [--json] [--all]
//   omabox-tree --bus-on   (only turns the box's accessibility bus on: omabox run, before a command
//                           with --force-renderer-accessibility, #551)
//   omabox-tree ... --click TEXT [--index N]
//   omabox-tree ... --controls [--texts]
//   omabox-tree ... --act VERB --bus BUS --path PATH --role ROLE --name NAME [--option TEXT [--index N]]
//
// Run by `omabox tree` inside the box (box_exec: the box's session bus and pid numbering), never on the
// host, where it would read the real desktop's apps: it refuses outside a box. PID is the window's
// process as the box's Hyprland has it, which is the AT-SPI application's (NOTES finding 244); TITLE
// picks that application's window (its frame's name) when it has several; WxH is the window's size,
// and what lies wholly outside it (a long page scrolled out) is left out. An application's only frame
// stands for a window whose title it does not name only when it is the window's size and N (the
// application's other windows of that size, from `omabox tree`) is 0 (#302): an app can publish one of
// its windows (egui's root viewport, not its child ones), and that one's tree is not this window's.
// --peers: the application's other windows titled TITLE, as Hyprland has them (their sizes, * after the
// active one; --active: whether this one is it): a title is enough only when one window and one frame
// have it, else size and then the active one tell (#700, frame_of_several). --address: the window's own in
// Hyprland, under which the frame it was told to be is kept in $XDG_RUNTIME_DIR/omabox-tree.told.
//
// A line is `role "name" 'text' =value [states] @x,y wxh`, indented two spaces a level; the bounds are
// in window coordinates, what `omabox click --window` takes. Anonymous containers, hidden nodes, a
// control's own label and wrappers repeating their parent's name are left out (--all keeps them).
// A password field's text is never read, only its length: `'(hidden: N characters)'` (#586). A web
// document Chromium or Electron gives in physical pixels on a scaled monitor is said in logical ones,
// as the rest (#585, doc_scale).
// --find TEXT prints only the lines holding TEXT (any case; not in the bounds), each after its
// printed ancestors (a name or text is looked through whole, past what is printed of it, #671: a very long
// one up to TEXT_MOST characters, and that is said on a line of its own):
// `list "Options" > check box "Dark mode" [checked] @12,40 140x24`. A TEXT ending
// in `[STATE ...]` also matches a line whose states include each of those, in any order, the rest
// of TEXT held by the line before its states (#319): `"Dark mode" [checked]` finds
// `check box "Dark mode" [focused checked]`, not `[unchecked]`.
// --past (`--wait --tree`, #678): --json, and for each name, text or value longer than it prints, a
// `name_past`, `text_past` or `value_past`: {"length", "count", "whole", "sum", "end"}, its characters, how many
// the app says it has, whether it was read to its end (TEXT_MOST), a sum of what was read and the end of it.
//
// Before reading, it sets org.a11y.Status.IsEnabled and ScreenReaderEnabled (what a screen reader
// sets): Qt apps export their tree only then, and follow it live; AccessKit apps (egui, winit) before
// accesskit_unix 0.22 watch only ScreenReaderEnabled (#237); GTK4 exports always. at-spi2-core 2.61
// and later have no ScreenReaderEnabled: left alone there, said only when PID is not on the bus. One
// that just turned either on waits up to 3 s for PID's application to register (again).
//
// --layer (#254, NOTES finding 358): a layer surface's tree instead of a window's. Its frame has no
// name (Quickshell's), so it is the one of PID's applications' frames that is WxH (the empty `gtk`
// application Omarchy's QT_QPA_PLATFORMTHEME adds beside Quickshell's `Qt` one has none); --active
// tells frames of one size apart when `omabox tree` knows that the layer is (yes) or is not (no) the
// one of them with the keyboard: applied only when exactly one of them is active. Bounds are the
// surface's own plus --offset (the layer's place on the screen: what `omabox click X Y` takes).
//
// A layer's text (#467, NOTES finding 727): Qt Quick publishes an item only when its QML gives it an
// Accessible role or name, so Omarchy's bar and its plugins' widgets publish nothing. The box's shell
// runs with tools/qtext preloaded, which answers on $XDG_RUNTIME_DIR/omabox-qtext/PID with each of its
// windows (size, whether active, the layer's namespace) and the text drawn in it. The layer's window
// there is the one --namespace NS names, else the one of its size (--active as above); its text items
// are printed as `text "WORDS" @x,y wxh` lines one level under the frame, after whatever AT-SPI has
// (a text AT-SPI already said is not said again; one drawn twice is, but for a copy over the other, as
// a shadow is), and --find and --click take them as any node. With
// nothing on AT-SPI (no bus, no frame, an empty one), the frame's line is the window's.
//
// --click TEXT (#318): instead of the tree, where `omabox click --find TEXT` clicks: the middle of the
// visible part of the one node named TEXT (any case; an exact name wins over a part of one, a
// control over a label), in the coordinates the bounds are in, "X Y" and its line on stdout. Hidden
// nodes and what is outside the window are read too, to say why one cannot be clicked: not showing
// and visible (itself or an ancestor), no bounds, nothing of it inside the window and every
// ancestor's bounds (scrolled out; a Qt dock widget's, placed relative to the dock: finding 244),
// disabled. Several in view: exit 8 with their lines, numbered for --index N.
//
// --controls (#597, NOTES finding 927): instead of the tree, the window's controls as one JSON array in
// the walk's order, read under the same rules (what tree leaves out is not listed, but for one wholly
// outside the window or its page's view: listed, in_view false, step 5), each
//   {"bus": ":1.7", "path": "/org/a11y/atspi/accessible/12", "role": "button", "name": "Open",
//    "value": null, "states": [...], "x": 10, "y": 40, "w": 80, "h": 30, "in_view": true,
//    "in": "alpha", "how": {"how": "action", "action": "click", "index": 0}}
// bus and path are the accessible's (its identity on the bus, as long as the widget lives); value is a
// field's text (a password field's length only, #586), a combo box's shown choice, a slider's value;
// a control with no name has "description" after it when it publishes one (an icon's tooltip, #702);
// x..h are absent without bounds; in_view is false when nothing of it is inside the window and what it
// is in (scrolled out), or it or an ancestor is not showing; `in` names the row, tab or dialog it sits
// in (that one's name, else the first texts inside it), null outside one; how is how a press would go:
// "action" (with the action's name as published and its index), "select" (a row, through its parent's
// Selection), "pointer" (no action to take), "disabled", "refused" (a slider, a spin button). Which
// roles are controls and which action a press takes: controls.h. With --layer, what the layer
// publishes on AT-SPI (its text read by tools/qtext is not a control): often nothing, `[]`. A walk cut
// short (its deadline, its node budget, an app that stopped answering) adds the line
// `omabox-tree: read: cut` on stderr, alone and always in those words, after the words for people, in
// every mode but --click and --act (whose answers say it): the CLI matches it whole (Reading.whole),
// and takes nothing that such a read does not hold as gone (#603). A --find that found nothing adds
// `omabox-tree: find: to the end`: this helper looks through a text past its 4000th character (#671); one
// in a box started by an older omabox does not, and does not say so.
//
// --controls --texts (#701): {"controls": that array, "texts": [...]}: the texts the same walk passes over,
// for `press` to compare: {"bus", "path", "role", "text", "in_view", "cut", "length", "x".."h"}. What shows,
// or is scrolled out of view, in a text's role (SAYS_ROLES; the window itself by its title), and is not said
// by a control or by a text it is in. Nothing under a password field. cut: TEXT is the first FULL characters of
// one with `length` (-1: not known).
//
// --act VERB --bus BUS --path PATH --role ROLE --name NAME [--option TEXT [--index N]] (#597 step 3,
// NOTES finding 929): walks as --controls does, finds the control whose bus name and object path are
// BUS and PATH, checks its role and name are ROLE and NAME as --controls prints them (else exit 3, the
// answer's "stale": "gone", "role", "name", or "not reached" when the walk was cut short), then does
// one thing and prints one JSON object: "verb", "role", "name", "did" (what it did: `action click`,
// `select`, `set text`, ...), the control's bounds (x, y, w, h) where useful, and what it read back.
// No pointer and no keyboard here: where one is needed it says "need": "pointer" or "keys" (exit 0,
// nothing done) and the CLI does it. A disabled control (no SENSITIVE), a slider and a spin button
// are refused (exit 1) for every verb but read and scroll. Nothing secret: a password field's text
// is never read, only its length (#586), and fill's text is never printed.
//   press             the action --controls chose (re-derived here, never the caller's index); a row
//                     whose list selects goes as select; none: need pointer. False or an error: exit 1;
//                     no answer in the call's time: "answered": false, exit 0 (sent, not answered).
//   select            a row: its parent's Selection.select_child, read back from SELECTED (500 ms);
//                     else its own toggle or select action (never activate or open). "selected"; not
//                     selected after it: exit 1.
//   fill              the text on stdin (never argv): EditableText.set_text_contents, read back through
//                     Text until it holds still (500 ms): "reads" and "equal", else exit 1; a password
//                     field by "length" and "reads_length" only. No EditableText, or the set refused:
//                     need keys.
//   read              a field's text ("reads"; a password field's "length"), a combo box's shown
//                     choice, else the control's value; and its states.
//   choose-selection  --option TEXT through the combo box's own Selection (its index among the options
//                     under it); never an inner menu's or list's (true, and nothing, in GTK 3 and Qt).
//   choose-option     --option TEXT by that option's own select or click action.
//                     Both read the shown choice back (500 ms): "chose", "reads", "options" (the names
//                     seen); not taken: exit 1, nothing else changed. --index N: the Nth of several
//                     options of that name.
//   open              a combo box opened by its open, press or click action, or its toggle-button
//                     child's (GTK 4's DropDown): "expanded", "showing" (options showing), "options",
//                     and with --option TEXT the showing option's bounds ("option", window coordinates,
//                     its name or first texts), for the CLI to click; none: exit 1. No action to open it:
//                     need pointer, unless it is open already (the CLI's click opened it): then read
//                     as opened, "did": "nothing (open already)".
//   focus             grab_focus, else a `Set Focus` action (never the field's activate), read back from
//                     FOCUSED (500 ms): "focused"; false: need pointer.
//   scroll            Component.scroll_to: "before", "after", "moved", "in_view"; false, an error, or
//                     no move while it was out of view: exit 1, naming omabox scroll.
//
// An unnamed node takes the name of what labels it (LABELLED_BY: an entry and its label), and a node
// is read once however many parents it has (some Qt WebEngine nodes sit under two).
//
// Exit: 0 printed; 1 --find or --click matched nothing; 3 no tree for that window (said why); 4 the box has no
// accessibility bus; 5 the layer's frame has nothing under it and no text is read from it; 6 several frames are the layer's size, or the window's title,
// and cannot be told apart,
// or the app's only frame is the size of several of its windows; 7 the app's only frame is not the
// window's size (that window is not on the bus); 8 --click: several in view; 9 --click: the one
// matching cannot be clicked (said why); 2 usage, or outside a box. --act: 0 done (or a need said), 1
// refused or not taken, 3 stale (or no tree for that window), 4 and 124 as for a read.
#define _GNU_SOURCE
#include <atspi/atspi.h>
#include <gio/gio.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <errno.h>
#include <fcntl.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>

#include "../common/box.h"
#include "controls.h"

#define BUDGET 4000      // nodes visited at most (a long page is tens of thousands)
#define HIDDEN_MOST 4000 // the text view: rows not showing that are none of BUDGET and of LIST_CAP (#657);
                         // those after them count in both, or a page of hidden lists would take all day
#define FULL 4000        // characters of a name, text or value printed at most (#314: --json; the text view
                         // cuts them at NAME_W and VALUE_W). --find and --click look past them (#671)
#define TEXT_PART 262144 // --find, --past: characters of a long text asked for at a time
#define TEXT_MOST 8388608 // --find, --past: characters of long texts looked through at most, in one read
#define NAME_W 80        // a name's or text's characters in the text view
#define VALUE_W 40       // a value's
#define MAX_CHILDREN 500 // children of one node read at most
#define LIST_CAP 50      // the text view's children of one node (a list's rows), #542: what is beside a
                         // long list is read too; --find, --click, --json and --all read them all. One
                         // that is not showing is none of the 50 (#657)
#define MAX_DEPTH 64

static int opt_all, opt_json, opt_past, opt_controls, opt_texts, win_w = -1, win_h = -1, opt_layer, layer_ox, layer_oy, active_hint = -1, twins;
static const char *peers; // --peers: the app's other windows of --title's title
static const char *address; // --address: the window's, to know its frame again (told_frame)
static const char *find, *click, *layer_ns;
static int qt_app; // the window's application is a Qt one (main)
static int nodes, lines, matched, truncated, click_index;
static int cut_lists, cut_rows;  // lists the text view capped at LIST_CAP, and the rows left out (#567)
static int cut_names, cut_texts, cut_vals; // strings the text view printed cut (#659)
static int cut_full;             // one of those is longer than --json prints (FULL)
static glong full = FULL;        // characters of a name or value kept: all of them for --find, --click and --past (#671)
static int text_left = TEXT_MOST, texts_left; // what is left of TEXT_MOST; texts not looked through to their end
static int hidden_left = HIDDEN_MOST;
static int was_unshown; // walk's word to its caller: the node was left out as not showing (#657)
// --deadline-ms (#542): the walk stops between nodes once it is past (late), and keeps what it read;
// a call the app did not answer in time stops it too (stalled, #532: an app's bridge blocked for
// seconds would otherwise cost the call's timeout on every node after it).
static double deadline_at;
static int deadline_ms, late, stalled, call_ms = 2000;
static int cut_short(void);
static double now(void);
// Whether E is a call the app did not answer in time (D-Bus's no-reply or timeout).
static int noreply;   // a call some app did not answer in time, seen anywhere (an error, a log line)
static int no_reply_text(const char *m) {
    return m && (strstr(m, "imeout") || strstr(m, "id not receive a reply") || strstr(m, "NoReply"));
}
static int no_answer(GError *e) {
    if (!e) return 0;
    int no = (e->domain == G_DBUS_ERROR && (e->code == G_DBUS_ERROR_NO_REPLY || e->code == G_DBUS_ERROR_TIMED_OUT ||
                                            e->code == G_DBUS_ERROR_TIMEOUT)) ||
             no_reply_text(e->message);
    if (no) noreply = 1;
    return no;
}

// libatspi's child reads, a call the app does not answer in time noted (noreply, stalled's cause).
static gint child_count(AtspiAccessible *a) {
    GError *e = NULL;
    gint n = atspi_accessible_get_child_count(a, &e);
    // (libatspi says a call with no reply as -1 and no error: seen with an app stopped mid-session)
    if (!no_answer(e) && n < 0 && !e) noreply = 1;
    g_clear_error(&e);
    return n;
}
static AtspiAccessible *child_at(AtspiAccessible *a, gint i) {
    GError *e = NULL;
    AtspiAccessible *c = atspi_accessible_get_child_at_index(a, i, &e);
    no_answer(e);
    g_clear_error(&e);
    return c;
}
static GString *out;
static GHashTable *seen; // the nodes read, by bus name and path
static GHashTable *said; // --layer: the names and texts AT-SPI's nodes printed (a text item says none again)

// --click: whether the node being read is under one that is not showing and visible, and the part
// of the window in view there (the window's, cut by each ancestor's bounds).
static int hidden, clip[4], have_clip;
// The part of the nearest page document in view (#552): an iframe's rows scrolled out of it lie
// outside it while inside the window, and are left out as those outside the window are.
static int doc_clip[4], have_doc;
struct hit { char *line; int exact, label, hidden, disabled, hasb, hasvis, vis[4], in_dlg; };
// --click (#543): the showing dialogs and alerts read (libadwaita's alert dialog lives in the window's
// tree, over it, without MODAL), and whether the node being read is inside one: a control behind one
// is refused, as a click there lands on the dialog.
#define DLG_MAX 16
static int ndlg, in_dlg, dlg_b[DLG_MAX][4];
static char *dlg_line[DLG_MAX];
static GPtrArray *hits;

// The printed ancestors of the node being read, for --find's path: as the text view says them, and
// whole for --json.
static char *path[MAX_DEPTH], *path_full[MAX_DEPTH];
static int path_cut[MAX_DEPTH]; // its name is cut there and not counted yet (cut_names)
static int path_n;

static const struct { AtspiStateType st; const char *word; } SHOWN[] = {
    {ATSPI_STATE_FOCUSED, "focused"},   {ATSPI_STATE_CHECKED, "checked"},
    {ATSPI_STATE_SELECTED, "selected"}, {ATSPI_STATE_PRESSED, "pressed"},
    {ATSPI_STATE_EXPANDED, "expanded"}, {ATSPI_STATE_INDETERMINATE, "mixed"},
    {ATSPI_STATE_EDITABLE, "editable"}, {ATSPI_STATE_READ_ONLY, "readonly"},
    {ATSPI_STATE_MODAL, "modal"},       {ATSPI_STATE_ACTIVE, "active"},
    {ATSPI_STATE_BUSY, "busy"},         {ATSPI_STATE_INVALID_ENTRY, "invalid"},
};
static const char *CONTAINERS[] = {"filler", "panel", "section", "unknown", "grouping", "scroll pane", "viewport",
    "layered pane", "split pane", "redundant object", "invalid", "internal frame", "block quote", "static",
    "landmark", "form", "paragraph", NULL};
static const char *TEXT_ROLES[] = {"text", "entry", "password text", "terminal", "label", "static", "paragraph",
    "heading", "document text", "editbar", NULL};
// --texts: the roles whose words a person reads on the screen, beside TEXT_ROLES (another's name is a label
// for it: a panel's, a tool bar's, an icon's).
static const char *SAYS_ROLES[] = {"table cell", "table column header", "table row header", "column header", "row header",
    "status bar", "notification", "alert", "dialog", "tool tip", "info bar", "caption", "description term",
    "description value", "block quote", "log", "timer", "marquee", "math", "comment", "footer", "header", "list item", NULL};
static const char *CHECKABLE[] = {"check box", "radio button", "toggle button", "check menu item",
    "radio menu item", "switch", NULL};

static int in(const char *s, const char **set) {
    for (; *set; set++)
        if (strcmp(s, *set) == 0) return 1;
    return 0;
}

// g cut to n characters, its last one an ellipsis, when it is longer.
static void cut_to(GString *g, glong n) {
    if (g_utf8_strlen(g->str, -1) > n) {
        char *end = g_utf8_offset_to_pointer(g->str, n - 1);
        g_string_truncate(g, end - g->str);
        g_string_append(g, "…");
    }
}

// Whether the text view cuts s, of at most n characters there.
static int longer(const char *s, glong n) { return s && g_utf8_strlen(s, -1) > n; }

// s as the text view says it: at most n characters.
static char *cut(const char *s, glong n) {
    GString *g = g_string_new(s);
    cut_to(g, n);
    return g_string_free(g, FALSE);
}

// One line of text: U+FFFC (an embedded child) and private-use glyphs (icon fonts) out, runs of
// white space as one space, at most n characters. clean_on: S after what G has of it already (BEGUN: a
// character was said; SPACE: white space since).
static void clean_on(GString *g, const char *s, int *begun, int *space) {
    for (const char *p = s ? s : ""; *p; p = g_utf8_next_char(p)) {
        gunichar c = g_utf8_get_char_validated(p, -1);
        if (c == (gunichar)-1 || c == (gunichar)-2) break;
        if (c == 0xFFFC || (c >= 0xE000 && c <= 0xF8FF) || c >= 0xF0000) continue; // (Nerd Fonts: both planes)
        if (g_unichar_isspace(c)) { *space = *begun; continue; }
        if (*space) g_string_append_c(g, ' ');
        *space = 0, *begun = 1;
        g_string_append_unichar(g, c);
    }
}
static char *clean(const char *s, glong n) {
    GString *g = g_string_new(NULL);
    int begun = 0, space = 0;
    clean_on(g, s, &begun, &space);
    cut_to(g, n);
    return g_string_free(g, FALSE);
}

static void json_str(GString *g, const char *s) {
    g_string_append_c(g, '"');
    for (const unsigned char *p = (const unsigned char *)s; *p; p++) {
        if (*p == '"' || *p == '\\') g_string_append_printf(g, "\\%c", *p);
        else if (*p < 0x20) g_string_append_printf(g, "\\u%04x", *p);
        else g_string_append_c(g, *p);
    }
    g_string_append_c(g, '"');
}

// s as --json prints a name, text or value: at most FULL characters.
static void json_cut(GString *g, const char *s) {
    char *c = cut(s, FULL);
    json_str(g, c);
    g_free(c);
}

static char *role_of(AtspiAccessible *a) {
    char *r = atspi_accessible_get_role_name(a, NULL);
    return r ? r : g_strdup("?");
}
static char *name_of(AtspiAccessible *a, glong n) {
    char *raw = atspi_accessible_get_name(a, NULL), *s = clean(raw, n);
    g_free(raw);
    return s;
}

// An unnamed node's name from what labels it (LABELLED_BY: an entry and the label beside it).
static char *label_of(AtspiAccessible *a) {
    GArray *rels = atspi_accessible_get_relation_set(a, NULL);
    char *s = NULL;
    for (guint i = 0; rels && i < rels->len; i++) {
        AtspiRelation *r = g_array_index(rels, AtspiRelation *, i);
        if (!s && atspi_relation_get_relation_type(r) == ATSPI_RELATION_LABELLED_BY && atspi_relation_get_n_targets(r) > 0) {
            AtspiAccessible *t = atspi_relation_get_target(r, 0);
            if (t) {
                s = name_of(t, full);
                if (!*s) g_clear_pointer(&s, g_free);
                g_object_unref(t);
            }
        }
        g_object_unref(r);
    }
    if (rels) g_array_free(rels, TRUE);
    return s;
}

// The value of attribute KEY of A (libatspi's GetAttributes), or NULL.
static char *attribute_of(AtspiAccessible *a, const char *key) {
    GHashTable *h = atspi_accessible_get_attributes(a, NULL);
    if (!h) return NULL;
    const char *v = g_hash_table_lookup(h, key);
    char *r = v ? g_strdup(v) : NULL;
    g_hash_table_unref(h);
    return r;
}

// Whether A advertises an action that does something when clicked (click, press, activate, jump; any
// case: Qt says `Press`, #597), beyond the ones Chromium puts on nearly every node (#544). Its Action
// interface only when it says it has one: never GetAll, nor an interface a node does not advertise
// (both have crashed Qt's bridge).
static int clickable(AtspiAccessible *a) {
    AtspiAction *ac = atspi_accessible_get_action_iface(a);
    if (!ac) return 0;
    gint n = atspi_action_get_n_actions(ac, NULL);
    int yes = 0;
    for (gint i = 0; i < MIN(n, 8) && !yes; i++) {
        char *nm = atspi_action_get_action_name(ac, i, NULL);
        yes = nm && (!g_ascii_strcasecmp(nm, "click") || !g_ascii_strcasecmp(nm, "press") ||
                     !g_ascii_strcasecmp(nm, "activate") || !g_ascii_strcasecmp(nm, "jump"));
        g_free(nm);
    }
    g_object_unref(ac);
    return yes;
}

// The text a shot would be read for, when the name does not carry it. An editable combo box (an
// input with suggestions: Chromium, Qt WebEngine) holds its typed text itself; a closed one's Text
// is a placeholder for its menu, and its choice is combo_choice's.
//
// A password field's text is never read (#586), only its length (the Text interface's character
// count), said `(hidden: N characters)`: a shot shows as many bullets, an agent that typed with
// `keys --pass` sees all of it went in, and `--wait --tree` still sees each key change the field. Nor
// is anything of a node whose role could not be read (role_of's "?": it may be one). Nor anything
// under either (walk's `secret`): a toolkit that shows the field's content as a child text or label
// would otherwise have it read there; such a child is said by its role and states alone. No
// toolkit's mask is relied on.
static int secret_role(const char *role) {
    return !strcmp(role, "password text") || !strcmp(role, "?");
}
// MORE (when given): whether the text goes on past what is returned of it; text_count then has its length.
static glong text_count;
static char *text_of(AtspiAccessible *a, const char *role, int editable, int *more) {
    if (more) *more = 0;
    if (!strcmp(role, "?")) return g_strdup("");
    if (!in(role, TEXT_ROLES) && !(editable && strcmp(role, "combo box") == 0)) return g_strdup("");
    AtspiText *t = atspi_accessible_get_text_iface(a);
    if (!t) return g_strdup("");
    gint n = atspi_text_get_character_count(t, NULL);
    if (secret_role(role)) {
        g_object_unref(t);
        return n > 0 ? g_strdup_printf("(hidden: %d character%s)", n, n == 1 ? "" : "s") : g_strdup("");
    }
    char *raw = n > 0 ? atspi_text_get_text(t, 0, MIN(n, FULL), NULL) : NULL, *s = clean(raw, FULL);
    g_free(raw);
    g_object_unref(t);
    if (n > FULL) {
        text_count = n;
        if (more) *more = 1;
        if (!g_str_has_suffix(s, "…")) { // (white space taken out: shorter than FULL, and cut all the same)
            char *c = g_strconcat(s, "…", NULL);
            g_free(s);
            s = cut(c, FULL);
            g_free(c);
        }
    }
    return s;
}

// A value's own text ("50 %"), else its number. Qt has no text for a value and warns of each asking in
// the app's own log (#667, finding 968): there the number is asked at once.
static char *value_of(AtspiAccessible *a) {
    AtspiValue *v = atspi_accessible_get_value_iface(a);
    if (!v) return NULL;
    GError *e = NULL;
    char *txt = qt_app ? NULL : atspi_value_get_text(v, NULL), *r = NULL;
    if (txt && *txt) r = clean(txt, full);
    else {
        gdouble cur = atspi_value_get_current_value(v, &e);
        if (!e) r = g_strdup_printf("%g", cur);
    }
    g_clear_error(&e);
    g_free(txt);
    g_object_unref(v);
    return r;
}

// The most options of a combo box looked at, within the deadline (#610: a list of countries has 249).
#define OPTIONS_MAX 5000
// The one item A's own Selection holds, by its name: GTK 3's combo box named by something else than its
// choice says the choice nowhere else (#702). NULL: no Selection, nothing chosen, or an item with no name.
static char *selection_choice(AtspiAccessible *a) {
    AtspiSelection *s = atspi_accessible_get_selection_iface(a);
    if (!s) return NULL;
    char *r = NULL;
    AtspiAccessible *it = atspi_selection_get_n_selected_children(s, NULL) == 1 ? atspi_selection_get_selected_child(s, 0, NULL) : NULL;
    if (it) {
        r = name_of(it, full);
        if (!*r) g_clear_pointer(&r, g_free);
        g_object_unref(it);
    }
    g_object_unref(s);
    return r;
}
// A closed combo box's choice: what its Selection holds, else its (hidden) menu's selected item, as
// Chromium has it.
static char *combo_choice(AtspiAccessible *a) {
    char *own = selection_choice(a);
    if (own) return own;
    gint n = child_count(a);
    for (int i = 0; i < MIN(n, 4); i++) {
        AtspiAccessible *menu = child_at(a, i);
        if (!menu) continue;
        gint m = child_count(menu);
        for (int j = 0; j < MIN(m, OPTIONS_MAX) && !(deadline_at && now() > deadline_at); j++) {
            AtspiAccessible *it = child_at(menu, j);
            if (!it) continue;
            AtspiStateSet *ss = atspi_accessible_get_state_set(it);
            int sel = ss && atspi_state_set_contains(ss, ATSPI_STATE_SELECTED);
            if (ss) g_object_unref(ss);
            if (sel) {
                char *s = name_of(it, full);
                g_object_unref(it);
                g_object_unref(menu);
                if (*s) return s;
                g_free(s);
                return NULL;
            }
            g_object_unref(it);
        }
        g_object_unref(menu);
    }
    return NULL;
}

static int extents_in(AtspiAccessible *a, AtspiCoordType type, int b[4]) {
    AtspiComponent *c = atspi_accessible_get_component_iface(a);
    if (!c) return 0;
    GError *e = NULL;
    AtspiRect *r = atspi_component_get_extents(c, type, &e);
    g_object_unref(c);
    if (e || !r) { g_clear_error(&e); g_free(r); return 0; }
    b[0] = r->x, b[1] = r->y, b[2] = r->width, b[3] = r->height;
    g_free(r);
    return 1;
}

// Qt measures an element's window coordinates from its nearest dialog or window, and counts a Qt
// Quick popup with that role inside the window as one: the popup says 0,0 and its contents are
// relative to it. Its screen coordinates are right relative to the window's (a Wayland window's
// screen origin is 0,0 to Qt), so the popup's offset is the difference, and its contents take it.
// A QDockWidget's contents are a frame that says 0,0 the same way (finding 244, #318).
static int frame_sx, frame_sy, have_frame_screen, off_x, off_y;

static int extents(AtspiAccessible *a, int depth, const char *role, int b[4]) {
    if (!extents_in(a, ATSPI_COORD_TYPE_WINDOW, b)) return 0;
    int s[4];
    if (depth == 0) {
        have_frame_screen = extents_in(a, ATSPI_COORD_TYPE_SCREEN, s);
        if (have_frame_screen) frame_sx = s[0], frame_sy = s[1];
        off_x = off_y = 0;
    } else if (b[0] == 0 && b[1] == 0 && have_frame_screen && (!strcmp(role, "dialog") || !strcmp(role, "window") || !strcmp(role, "frame")) &&
               extents_in(a, ATSPI_COORD_TYPE_SCREEN, s)) {
        off_x = s[0] - frame_sx, off_y = s[1] - frame_sy;
    }
    b[0] += off_x, b[1] += off_y;
    return 1;
}

// An open combo box's list (#600): a popup, so what cuts the combo box off (its own bounds, a scrolled
// pane's) does not cut it. UNDER_COMBO: below a combo box, its list not met yet. GTK 3 gives the list's
// window coordinates from the popup's corner, and its screen ones from the window's: the difference is
// the popup's place. Chromium gives a <select>'s list the closed control's bounds, its options the
// place they opened at, those past the 20 it shows too, and keeps both when the list is scrolled: only
// a list it shows whole is believed.
#define SELECT_ROWS 20
static const char *COMBO_LISTS[] = {"menu", "popup menu", "list", "list box", "window", "tree", "table", "tree table", NULL};
static int under_combo, gtk3;

static void combo_list(AtspiAccessible *a, const char *role, int b[4], int hasb) {
    int s[4];
    if (!gtk3 || strcmp(role, "menu") || !hasb || !have_frame_screen || !extents_in(a, ATSPI_COORD_TYPE_SCREEN, s)) return;
    off_x = s[0] - frame_sx - (b[0] - off_x), off_y = s[1] - frame_sy - (b[1] - off_y);
    b[0] = s[0] - frame_sx, b[1] = s[1] - frame_sy;
}

// Whether TEXT is in s, any case.
static int holds(const char *s, const char *text) {
    char *a = g_utf8_casefold(s, -1), *b = g_utf8_casefold(text, -1);
    int r = strstr(a, b) != NULL;
    g_free(a);
    g_free(b);
    return r;
}

// A line's part after its text.
static void line_end(GString *body, const char *v, GPtrArray *states) {
    if (v) g_string_append_printf(body, " =%s", v);
    if (states->len) {
        g_string_append(body, " [");
        for (guint i = 0; i < states->len; i++) g_string_append_printf(body, "%s%s", i ? " " : "", (char *)states->pdata[i]);
        g_string_append_c(body, ']');
    }
}

// A node's line without its bounds; names, text and values cut as the text view has them when cut.
static GString *line_of(const char *role, const char *name, const char *text, const char *val, GPtrArray *states,
                        int cut_them) {
    char *n = cut_them ? cut(name, NAME_W) : g_strdup(name), *t = cut_them ? cut(text, NAME_W) : g_strdup(text),
         *v = val && cut_them ? cut(val, VALUE_W) : g_strdup(val);
    GString *body = g_string_new(role);
    if (*n) g_string_append_printf(body, " \"%s\"", n);
    if (*t) g_string_append_printf(body, " '%s'", t);
    line_end(body, v, states);
    g_free(n);
    g_free(t);
    g_free(v);
    return body;
}

// --find's TEXT ending in `[STATE ...]` (#319): the line's states hold each one named (any case,
// whole words, any order) and the line before its states holds what TEXT has before them: that part
// (empty: nothing there), or NULL when WANT names no states or one the line does not have.
static char *before_states(GPtrArray *states, const char *want) {
    size_t n = strlen(want);
    while (n && want[n - 1] == ' ') n--;
    if (!n || want[n - 1] != ']') return NULL;
    const char *open = NULL;
    for (const char *c = want; c < want + n; c++)
        if (*c == '[') open = c;
    if (!open || (open > want && open[-1] != ' ')) return NULL;
    char *inner = g_strndup(open + 1, want + n - 1 - (open + 1));
    char **words = g_strsplit_set(inner, " ", -1);
    int r = 1, any = 0;
    for (char **w = words; r && *w; w++) {
        if (!**w) continue;
        any = 1;
        int found = 0;
        for (guint i = 0; i < states->len && !found; i++) found = !g_ascii_strcasecmp(*w, states->pdata[i]);
        r = found;
    }
    g_strfreev(words);
    g_free(inner);
    return r && any ? g_strstrip(g_strndup(want, open - want)) : NULL;
}
static int holds_states(const char *role, const char *name, const char *text, const char *val,
                        GPtrArray *states, const char *want) {
    char *pre = before_states(states, want);
    if (!pre) return 0;
    GPtrArray *none = g_ptr_array_new();
    GString *head = line_of(role, name, text, val, none, 0);
    int r = !*pre || holds(head->str, pre);
    g_string_free(head, TRUE);
    g_ptr_array_free(none, TRUE);
    g_free(pre);
    return r;
}

// Words looked for in a line that comes in parts, any case: of what went by, only as much is kept as
// they may have begun in.
struct seek { char *want; GString *tail; int found; };
static void seek_on(struct seek *k, const char *s) {
    if (!k->want || k->found) return;
    char *f = g_utf8_casefold(s, -1);
    g_string_append(k->tail, f);
    g_free(f);
    gsize keep = strlen(k->want);
    k->found = strstr(k->tail->str, k->want) != NULL;
    if (k->tail->len > keep) g_string_erase(k->tail, 0, k->tail->len - keep);
}

static int utf16_units(const char *s) {
    int n = 0;
    for (; *s; s++) n += ((unsigned char)*s & 0xC0) != 0x80 ? 1 + ((unsigned char)*s >= 0xF0) : 0;
    return n;
}

// T asked for in parts (#671), so what is held of it is a part's size whatever its length: PART gets
// each with its white space in order, and says when it needs no more. Whether that was all of T: TEXT_MOST,
// the app or the deadline can keep the end from it. *COUNT: how long the app says it is.
static int text_in_parts(AtspiText *t, int (*part)(void *, const char *), void *to_part, gint *count) {
    GError *ce = NULL;
    gint n = atspi_text_get_character_count(t, &ce), at = 0;
    if (no_answer(ce)) stalled = 1;
    g_clear_error(&ce);
    *count = n;
    int begun = 0, space = 0, enough = 0;
    while (at < n && !enough && text_left > 0) {
        if (deadline_at && now() > deadline_at) { late = 1; break; }
        gint to = at + MIN(MIN(n - at, TEXT_PART), text_left);
        GError *e = NULL;
        char *raw = atspi_text_get_text(t, at, to, &e);
        if (no_answer(e)) stalled = 1;
        g_clear_error(&e);
        if (!raw || !*raw) { g_free(raw); break; }
        text_left -= to - at;
        // (Qt counts in UTF-16 units and leaves half a character out: the one a part's end cuts in two is
        // left to the next part, which has it whole)
        if (qt_app && to < n && utf16_units(raw) == to - at - 1) to--;
        GString *g = g_string_new(NULL);
        clean_on(g, raw, &begun, &space);
        g_free(raw);
        enough = part(to_part, g->str);
        g_string_free(g, TRUE);
        at = to;
    }
    return n >= 0 && at >= n;
}

struct seeks { struct seek all, head; };
static int seek_part(void *p, const char *s) {
    struct seeks *k = p;
    seek_on(&k->all, s), seek_on(&k->head, s);
    return k->all.found || k->head.found;
}

// --find in the line of A, whose text goes on past FULL (#671). One that TEXT_MOST or the app keeps from
// its end is counted (texts_left), and is no walk cut short: a --gone waits for a read that is not, and
// with such a text there would never be one. The deadline is one, as everywhere.
static int long_line_holds(AtspiAccessible *a, const char *role, const char *name, const char *val, GPtrArray *states) {
    AtspiText *t = atspi_accessible_get_text_iface(a);
    if (!t) return 0;
    char *pre = before_states(states, find);
    struct seeks k = {{g_utf8_casefold(find, -1), g_string_new(NULL), 0},
                      {pre ? g_utf8_casefold(pre, -1) : NULL, g_string_new(NULL), 0}};
    GPtrArray *none = g_ptr_array_new();
    GString *end = g_string_new("'"), *head_end = g_string_new("'"), *start = line_of(role, name, "", NULL, none, 0);
    g_string_append(start, " '");
    line_end(end, val, states);
    line_end(head_end, val, none);
    gint n;
    if (!seek_part(&k, start->str)) {
        if (text_in_parts(t, seek_part, &k, &n)) seek_on(&k.all, end->str), seek_on(&k.head, head_end->str);
        else if (!k.all.found && !k.head.found && !late && !stalled) texts_left++;
    }
    int r = k.all.found || k.head.found;
    g_free(k.all.want), g_free(k.head.want), g_free(pre);
    g_string_free(k.all.tail, TRUE), g_string_free(k.head.tail, TRUE);
    g_string_free(start, TRUE), g_string_free(end, TRUE), g_string_free(head_end, TRUE);
    g_ptr_array_free(none, TRUE);
    g_object_unref(t);
    return r;
}

// --past: what a string longer than --json prints comes to: its length, a sum of all of it and its end.
struct past { GChecksum *sum; GString *end; glong length; };
static int past_part(void *p, const char *s) {
    struct past *k = p;
    k->length += g_utf8_strlen(s, -1);
    g_checksum_update(k->sum, (const guchar *)s, -1);
    g_string_append(k->end, s);
    glong n = g_utf8_strlen(k->end->str, -1);
    if (n > NAME_W) g_string_erase(k->end, 0, g_utf8_offset_to_pointer(k->end->str, n - NAME_W) - k->end->str);
    return 0;
}
// `, "KEY_past": {...}` where S is longer than FULL, or goes on in A's own text (A NULL: S is all of it).
static void json_past(const char *key, const char *s, AtspiAccessible *a) {
    if (!a && !longer(s, FULL)) return;
    struct past k = {g_checksum_new(G_CHECKSUM_SHA1), g_string_new(NULL), 0};
    AtspiText *t = a ? atspi_accessible_get_text_iface(a) : NULL;
    gint count = -1;
    int whole = !a;
    if (t) whole = text_in_parts(t, past_part, &k, &count), g_object_unref(t);
    else if (!a) past_part(&k, s), count = k.length;
    g_string_append_printf(out, ", \"%s_past\": {\"length\": %ld, \"count\": %d, \"whole\": %s, \"sum\": \"%s\", \"end\": ", key,
                           k.length, count, whole ? "true" : "false", g_checksum_get_string(k.sum));
    json_str(out, k.end->str);
    g_string_append_c(out, '}');
    g_checksum_free(k.sum);
    g_string_free(k.end, TRUE);
}

// Prints a node's line, or not (--find); whether it printed the name cut (counted: its path entry is not
// counted again). LONGER_TEXT: the node, when its text goes on past TEXT.
static int emit(int depth, const char *role, const char *name, const char *text, const char *val,
                GPtrArray *states, int *b, AtspiAccessible *longer_text) {
    int name_cut = 0;
    // --find matches the whole strings (#314), whatever the text view shows of them.
    GString *body = line_of(role, name, text, val, states, 0);
    lines++;
    int hit = !find || holds(body->str, find) || holds_states(role, name, text, val, states, find) ||
              (longer_text && long_line_holds(longer_text, role, name, val, states));
    if (hit) {
        matched++;
        if (opt_json) {
            g_string_append(out, out->len ? ",\n " : "[");
            g_string_append_printf(out, "{\"depth\": %d, \"role\": ", depth);
            json_str(out, role);
            g_string_append(out, ", \"name\": ");
            json_cut(out, name);
            if (*text) { g_string_append(out, ", \"text\": "); json_cut(out, text); }
            if (val) { g_string_append(out, ", \"value\": "); json_cut(out, val); }
            if (opt_past) {
                json_past("name", name, NULL);
                json_past("text", text, longer_text);
                if (val) json_past("value", val, NULL);
            }
            g_string_append(out, ", \"states\": [");
            for (guint i = 0; i < states->len; i++) {
                if (i) g_string_append(out, ", ");
                json_str(out, states->pdata[i]);
            }
            g_string_append_c(out, ']');
            if (b) g_string_append_printf(out, ", \"x\": %d, \"y\": %d, \"w\": %d, \"h\": %d", b[0] + layer_ox, b[1] + layer_oy, b[2], b[3]);
            if (find) {
                g_string_append(out, ", \"path\": [");
                for (int i = 1; i < path_n; i++) {
                    if (i > 1) g_string_append(out, ", ");
                    json_str(out, path_full[i]);
                }
                g_string_append_c(out, ']');
            }
            g_string_append_c(out, '}');
        } else {
            if (find) {
                // The window itself (path[0]) is the one asked for: not repeated on every line.
                for (int i = 1; i < path_n; i++) {
                    g_string_append_printf(out, "%s > ", path[i]);
                    cut_names += path_cut[i], path_cut[i] = 0;
                }
            } else {
                for (int i = 0; i < depth; i++) g_string_append(out, "  ");
            }
            GString *shown = line_of(role, name, text, val, states, 1);
            cut_names += name_cut = longer(name, NAME_W);
            cut_texts += longer(text, NAME_W), cut_vals += longer(val, VALUE_W);
            // (a name read without --find is FULL long when it was cut there)
            cut_full |= longer_text || longer(name, FULL - 1) || longer(text, FULL - 1) || longer(val, FULL - 1);
            g_string_append(out, shown->str);
            g_string_free(shown, TRUE);
            if (b) g_string_append_printf(out, " @%d,%d %dx%d", b[0] + layer_ox, b[1] + layer_oy, b[2], b[3]);
            g_string_append_c(out, '\n');
        }
    }
    g_string_free(body, TRUE);
    return name_cut;
}

// The overlap of rectangles a and b into o; whether there is any.
static int meet(const int a[4], const int b[4], int o[4]) {
    int x0 = MAX(a[0], b[0]), y0 = MAX(a[1], b[1]), x1 = MIN(a[0] + a[2], b[0] + b[2]), y1 = MIN(a[1] + a[3], b[1] + b[3]);
    o[0] = x0, o[1] = y0, o[2] = MAX(x1 - x0, 0), o[3] = MAX(y1 - y0, 0);
    return o[2] > 0 && o[3] > 0;
}

// --click: a node named (or partly) TEXT, kept with its line as --find prints it.
static void hit(const char *role, const char *name, const char *text, const char *val, GPtrArray *states, int *b,
                int *vis, int disabled) {
    char *a = g_utf8_casefold(name, -1), *t = g_utf8_casefold(click, -1);
    int exact = !strcmp(a, t), part = strstr(a, t) != NULL;
    g_free(a);
    g_free(t);
    if (!part) return;
    struct hit *h = g_new0(struct hit, 1);
    GString *l = g_string_new(NULL);
    for (int i = 1; i < path_n; i++) g_string_append_printf(l, "%s > ", path[i]);
    GString *shown = line_of(role, name, text, val, states, 1);
    g_string_append(l, shown->str);
    g_string_free(shown, TRUE);
    if (b) g_string_append_printf(l, " @%d,%d %dx%d", b[0] + layer_ox, b[1] + layer_oy, b[2], b[3]);
    h->line = g_string_free(l, FALSE);
    h->exact = exact, h->hidden = hidden, h->disabled = disabled, h->hasb = b != NULL, h->hasvis = vis != NULL;
    h->label = !strcmp(role, "label") || !strcmp(role, "static");
    h->in_dlg = in_dlg > 0;
    if (vis) memcpy(h->vis, vis, sizeof h->vis);
    g_ptr_array_add(hits, h);
}

// A's key in `seen`, or NULL.
static char *seen_key(AtspiAccessible *a) {
    AtspiObject *o = ATSPI_OBJECT(a);
    if (!o->app || !o->app->bus_name || !o->path) return NULL;
    return g_strdup_printf("%s %s", o->app->bus_name, o->path);
}
// A node already read (under another parent): not again.
static int read_before(AtspiAccessible *a) {
    char *k = seen_key(a);
    return k && !g_hash_table_add(seen, k);
}

// A Chromium or Electron app's page (#544): its frame's attributes asked first (tree_main), and a
// placeholder document waited for (walk).
static int chromium;
// A web document in physical pixels (#585): on a monitor scaled by S, Chromium (and Electron) give a
// page's document and everything in it in the window's coordinates times S, where the views around
// it (its parent among them) are logical, as every other toolkit's. A document whose size over its
// parent's is the same factor both ways, and not 1, is scaled so: it and its subtree are divided by
// it (snapped to a 120th, Wayland's step for a scale). 0 outside such a subtree.
static double doc_scale;
// Inside a password field (or a node whose role could not be read): no name, text, value, label or
// hint of a node under it is read (#586, secret_role).
static int secret;
static double scale_of(const int b[4], const int *parent) {
    if (!parent || parent[2] < 16 || parent[3] < 16) return 0;
    double fx = (double)b[2] / parent[2], fy = (double)b[3] / parent[3];
    // (a rounding of each size: 1 px in either, as parent's sizes are whole logical pixels)
    double tol = 1.5 / MIN(parent[2], parent[3]) + 0.002;
    if (fabs(fx - fy) > 2 * tol || fx < 1.05 || fx > 4) return 0;
    double f = round((fx + fy) / 2 * 120) / 120;
    return fabs(fx - f) <= tol && fabs(fy - f) <= tol ? f : 0;
}
static void unscale(int b[4], double f) {
    int x0 = (int)lround(b[0] / f), y0 = (int)lround(b[1] / f);
    int x1 = (int)lround((b[0] + b[2]) / f), y1 = (int)lround((b[1] + b[3]) / f);
    b[0] = x0, b[1] = y0, b[2] = x1 - x0, b[3] = y1 - y0;
}
// WebKitGTK's own nodes above a page (#660): between the toolkit's widget and the page's document sit a
// `filler` and a `scroll pane` (on GTK 3 a socket's `filler` too) with neither SHOWING nor VISIBLE,
// though the document has both. One of those roles that leads to a showing document within 4 levels
// shows as its parent does. In a tab not shown GTK 4's widget above it is hidden; GTK 3 has it under a
// `page tab` that shows and is not selected (tab_off).
// Everything from the filler down is placed from the page's own corner, and its screen coordinates from
// the window's (Wayland: the window's screen origin is 0,0 to it): the difference is the page's place.
static int tab_off;
static void page_place(AtspiAccessible *a, int b[4]) {
    int s[4];
    if (!have_frame_screen || !extents_in(a, ATSPI_COORD_TYPE_SCREEN, s)) return;
    off_x += s[0] - frame_sx - b[0], off_y += s[1] - frame_sy - b[1];
    b[0] = s[0] - frame_sx, b[1] = s[1] - frame_sy;
}
static int leads_to_page(AtspiAccessible *a, const char *role, int depth) {
    if (strcmp(role, "filler") && strcmp(role, "scroll pane")) return 0;
    int found = 0;
    gint n = child_count(a);
    for (int i = 0; i < MIN(n, 4) && !found; i++) {
        AtspiAccessible *c = child_at(a, i);
        if (!c) continue;
        char *r = role_of(c);
        if (!strcmp(r, "document web")) {
            AtspiStateSet *ss = atspi_accessible_get_state_set(c);
            found = ss && atspi_state_set_contains(ss, ATSPI_STATE_SHOWING);
            if (ss) g_object_unref(ss);
        } else if (depth < 3) {
            found = leads_to_page(c, r, depth + 1);
        }
        g_free(r);
        g_object_unref(c);
    }
    return found;
}
static double placeholder_wait; // seconds spent waiting for placeholder documents, in all
static int saw_document;        // a page's document was read
#define PLACEHOLDER_WAIT 1.0

static int defunct(AtspiAccessible *a) {
    AtspiStateSet *ss = atspi_accessible_get_state_set(a);
    int r = !ss || atspi_state_set_contains(ss, ATSPI_STATE_DEFUNCT);
    if (ss) g_object_unref(ss);
    return r;
}

// --controls (#597): every node the walk is inside (printed or not), for a control's parent and its
// `in`. A row's `in` words are worked out once, when a control under it first asks.
// combo: for a combo box, 1 | COMBO_EDITABLE | COMBO_OPEN (#597 step 6); 0 for anything else.
enum { COMBO_EDITABLE = 2, COMBO_OPEN = 4 };
static struct { AtspiAccessible *a; const char *role, *name; char *in; int in_done, combo, ctl; char *says; } anc[MAX_DEPTH];
static int anc_n;
static GString *texts;  // --texts' array
static char *row_words; // emit_control's word to walk: a nameless row's first texts, its name in the listing
static AtspiAccessible *toggle_child(AtspiAccessible *x, int depth);
// The nearest combo box the node being read sits in: its combo flags, 0 for none.
static int combo_above(void) {
    for (int i = anc_n - 1; i >= 1; i--)
        if (anc[i].combo) return anc[i].combo;
    return 0;
}

static void box_json(GString *g, const int b[4]) {
    g_string_append_printf(g, "\"x\": %d, \"y\": %d, \"w\": %d, \"h\": %d", b[0] + layer_ox, b[1] + layer_oy, b[2], b[3]);
}

// The first texts (at most 3) under A that are not input nor a control's own: a nameless row's words
// ("alpha" beside its "Open" button). Bounded (4 levels, 40 nodes); nothing under a password field (#586).
static void texts_scan(AtspiAccessible *a, int depth, GString *g, int *left, int *found) {
    gint n = child_count(a);
    for (int i = 0; i < MIN(n, 16) && *left > 0 && *found < 3; i++) {
        AtspiAccessible *c = child_at(a, i);
        if (!c) continue;
        (*left)--;
        char *r = role_of(c);
        if (!secret_role(r)) {
            AtspiStateSet *ss = atspi_accessible_get_state_set(c);
            int editable = ss && atspi_state_set_contains(ss, ATSPI_STATE_EDITABLE);
            if (ss) g_object_unref(ss);
            if (in(r, TEXT_ROLES) && !editable) {
                char *s = name_of(c, NAME_W);
                if (*s) g_string_append_printf(g, "%s%s", g->len ? " " : "", s), (*found)++;
                g_free(s);
            } else if (!editable && depth < 4 && !ctl_in_set(r, CONTROL_ROLES)) { // (a button's own label: not the row's)
                texts_scan(c, depth + 1, g, left, found);
            }
        }
        g_free(r);
        g_object_unref(c);
    }
}

// The row, tab or dialog the node being read sits in (the nearest such ancestor, the window itself
// not counted): its name, else its first texts; NULL outside one, or when it has no words.
static const char *control_in(void) {
    for (int i = anc_n - 1; i >= 1; i--) {
        if (!ctl_in_set(anc[i].role, IN_ROLES)) continue;
        if (!anc[i].in_done) {
            anc[i].in_done = 1;
            if (*anc[i].name) anc[i].in = g_strdup(anc[i].name);
            else {
                GString *g = g_string_new(NULL);
                int left = 40, found = 0;
                texts_scan(anc[i].a, 0, g, &left, &found);
                anc[i].in = g->len ? g_string_free(g, FALSE) : (g_string_free(g, TRUE), NULL);
            }
        }
        return anc[i].in;
    }
    return NULL;
}

// --texts: whether WORDS, in what the node being read sits in, are said already: part of a control (a
// button's label, a field's text, a combo box's choice), or of the words of a row, a tab or a text.
// (GTK 3 has a notebook's page inside its tab, and a row may hold more than its name says: not theirs. The
// window, anc[0], is said by its title, which is no text of what is in it.)
static int words_said(const char *words) {
    for (int i = anc_n - 1; i >= 1; i--) {
        if (anc[i].combo) return 1;
        if (anc[i].ctl && !strcmp(anc[i].role, "page tab")) {
            if (!strcmp(anc[i].name, words)) return 1;
            continue;
        }
        if (anc[i].ctl && !ctl_is_row(anc[i].role)) return 1;
        if (anc[i].ctl && *anc[i].name && strstr(anc[i].name, words)) return 1;
        if (anc[i].says && strstr(anc[i].says, words)) return 1;
    }
    return 0;
}
// --texts: A's words (its text, else its name) as one object of the array; B its bounds, SHOWS whether any of
// it is in view. The words kept (to free), NULL when A is none to say.
static char *emit_text(AtspiAccessible *a, int depth, const char *role, const char *name, const char *text, int more,
                       const int *b, int shows) {
    const char *words = *text ? text : name;
    if (!*words || !b || hidden || secret || secret_role(role)) return NULL;
    if (depth > 0 && !in(role, TEXT_ROLES) && !in(role, SAYS_ROLES)) return NULL;
    if (words_said(words)) return NULL;
    AtspiObject *o = ATSPI_OBJECT(a);
    int cut_here = more || longer(words, FULL - 1);
    g_string_append(texts, texts->len ? ",\n " : "[");
    g_string_append(texts, "{\"bus\": ");
    json_str(texts, o->app && o->app->bus_name ? o->app->bus_name : "");
    g_string_append(texts, ", \"path\": ");
    json_str(texts, o->path ? o->path : "");
    g_string_append(texts, ", \"role\": ");
    json_str(texts, depth ? role : "window");
    g_string_append(texts, ", \"text\": ");
    json_str(texts, words);
    g_string_append_printf(texts, ", \"in_view\": %s, \"cut\": %s, \"length\": %ld, ", shows ? "true" : "false",
                           cut_here ? "true" : "false", more ? text_count : cut_here ? -1 : g_utf8_strlen(words, -1));
    box_json(texts, b);
    g_string_append_c(texts, '}');
    return g_strdup(words);
}

// A combo box's shown choice when it has no value and no selected item (Qt Quick: a child text holding
// it; GTK 4: a label under its toggle button): the first named text within two levels, its option
// lists (menu, list) not looked into.
static char *combo_shown(AtspiAccessible *a, int depth) {
    char *found = NULL;
    gint n = child_count(a);
    for (int i = 0; i < MIN(n, 4) && !found; i++) {
        AtspiAccessible *c = child_at(a, i);
        if (!c) continue;
        char *r = role_of(c);
        if (in(r, TEXT_ROLES) && !secret_role(r)) {
            found = name_of(c, full);
            if (!*found) {
                g_free(found);
                found = text_of(c, r, 0, NULL);
            }
            if (!*found) g_clear_pointer(&found, g_free);
        } else if (depth < 1 && strcmp(r, "menu") && strcmp(r, "list") && strcmp(r, "popup menu") && !secret_role(r)) {
            found = combo_shown(c, depth + 1);
        }
        g_free(r);
        g_object_unref(c);
    }
    return found;
}

// --act (#597 step 3): the control asked for (--bus, --path), as the walk found it: its role and name
// as --controls prints them (the stale check), and what a verb needs of it.
static enum ctl_verb act_verb = VERB_NONE;
static const char *act_bus, *act_path, *act_role, *act_name, *act_option;
static int act_stdin; // --stdin: the name, the option and fill's text come on stdin
static int act_index;
static struct {
    int found; // 1 a control, 2 there but no control (a field no longer editable, a role that is none)
    AtspiAccessible *a, *parent;
    char *role, *name, *value, *action;
    int act_i, disabled, in_view, hasb, b[4], hasvis, vis[4], offx, offy;
    enum ctl_how how;
    double scale;
} tgt;
static int is_target(AtspiAccessible *a) {
    AtspiObject *o = ATSPI_OBJECT(a);
    return o->app && o->app->bus_name && o->path && !strcmp(o->app->bus_name, act_bus) && !strcmp(o->path, act_path);
}

// The node --act asked for, as a verb needs it (FOUND as tgt's).
static void keep_target(AtspiAccessible *a, int found, const char *role, const char *name, const int *b, const int *vis) {
    tgt.found = found;
    tgt.a = g_object_ref(a);
    tgt.role = g_strdup(role), tgt.name = g_strdup(name);
    if ((tgt.hasb = b != NULL)) memcpy(tgt.b, b, sizeof tgt.b);
    if ((tgt.hasvis = vis != NULL)) memcpy(tgt.vis, vis, sizeof tgt.vis);
    tgt.offx = off_x, tgt.offy = off_y, tgt.scale = doc_scale;
}

// --controls: the control A as one object of the array (controls.h says which nodes are controls);
// VIS the part of it that shows (NULL: out of view), where a pointer reaches it (#609). With --act, the
// control asked for, kept in tgt instead.
static void emit_control(AtspiAccessible *a, const char *role, const char *name, const char *val, GPtrArray *states,
                         const int *b, const int *vis, int disabled) {
    AtspiObject *o = ATSPI_OBJECT(a);
    // Its action, when it has an Action interface (asked only when advertised, as clickable()).
    char *act = NULL;
    int act_i = -1;
    AtspiAction *ac = atspi_accessible_get_action_iface(a);
    if (ac) {
        GError *e = NULL;
        gint n = atspi_action_get_n_actions(ac, &e);
        no_answer(e);
        g_clear_error(&e);
        char *names[16] = {0};
        for (gint i = 0; i < MIN(n, 16); i++) names[i] = atspi_action_get_action_name(ac, i, NULL);
        act_i = ctl_pick_action((const char *const *)names, MIN(MAX(n, 0), 16), ctl_is_row(role), ctl_is_field(role));
        if (act_i >= 0) act = g_strdup(names[act_i]);
        for (int i = 0; i < 16; i++) g_free(names[i]);
        g_object_unref(ac);
    }
    // A row's parent selects it (rule 3): its Selection, only when the parent advertises one.
    int selects = 0;
    if (ctl_is_row(role) && anc_n > 0) {
        AtspiSelection *s = atspi_accessible_get_selection_iface(anc[anc_n - 1].a);
        if (s) selects = 1, g_object_unref(s);
    }
    enum ctl_how how = ctl_how_of(role, disabled, selects, act_i);
    // A nameless row (GTK 4's list items) is named by its first texts, as its controls' `in` says it
    // (#597 step 2): what a listing prints and a press by name finds. Never under a password field.
    char *own = NULL;
    if (!*name && ctl_is_row(role) && !secret) {
        GString *g = g_string_new(NULL);
        int left = 40, found = 0;
        texts_scan(a, 0, g, &left, &found);
        own = g_string_free(g, FALSE);
    }
    if (act_verb != VERB_NONE) {
        keep_target(a, 1, role, own ? own : name, b, vis);
        g_free(own);
        tgt.parent = anc_n > 0 ? g_object_ref(anc[anc_n - 1].a) : NULL;
        tgt.value = g_strdup(val);
        tgt.action = act;
        tgt.act_i = act_i, tgt.how = how, tgt.disabled = disabled, tgt.in_view = vis != NULL;
        return;
    }
    const char *where = control_in();
    // One with no name (an icon alone): what describes it, its tooltip in most toolkits (#702). Asked
    // of those only: a call each.
    char *desc = NULL;
    if (!*name && !(own && *own) && !secret && !secret_role(role)) {
        char *raw = atspi_accessible_get_description(a, NULL);
        desc = clean(raw, FULL);
        g_free(raw);
    }

    g_string_append(out, out->len ? ",\n " : "[");
    g_string_append(out, "{\"bus\": ");
    json_str(out, o->app && o->app->bus_name ? o->app->bus_name : "");
    g_string_append(out, ", \"path\": ");
    json_str(out, o->path ? o->path : "");
    g_string_append(out, ", \"role\": ");
    json_str(out, role);
    g_string_append(out, ", \"name\": ");
    json_str(out, own ? own : name);
    g_free(row_words);
    row_words = own;
    if (desc && *desc) g_string_append(out, ", \"description\": "), json_str(out, desc);
    g_free(desc);
    g_string_append(out, ", \"value\": ");
    if (val) json_str(out, val);
    else g_string_append(out, "null");
    g_string_append(out, ", \"states\": [");
    for (guint i = 0; i < states->len; i++) {
        if (i) g_string_append(out, ", ");
        json_str(out, states->pdata[i]);
    }
    g_string_append_c(out, ']');
    if (b) g_string_append(out, ", "), box_json(out, b);
    g_string_append_printf(out, ", \"in_view\": %s, \"visible\": ", vis ? "true" : "false");
    if (vis) g_string_append_c(out, '{'), box_json(out, vis), g_string_append_c(out, '}');
    else g_string_append(out, "null");
    g_string_append(out, ", \"in\": ");
    if (where) json_str(out, where);
    else g_string_append(out, "null");
    g_string_append_printf(out, ", \"how\": {\"how\": \"%s\"", HOW_WORD[how]);
    if (how == HOW_ACTION) {
        g_string_append(out, ", \"action\": ");
        json_str(out, act);
        g_string_append_printf(out, ", \"index\": %d", act_i);
    }
    g_string_append(out, "}}");
    g_free(act);
}

// Neither showing nor visible: what the text view leaves out, with all that is under it.
static int is_stateless(AtspiStateSet *ss) {
    return ss && !atspi_state_set_contains(ss, ATSPI_STATE_SHOWING) && !atspi_state_set_contains(ss, ATSPI_STATE_VISIBLE);
}

// The first of A's children FROM..TO-1 that the text view would have had to read (one that shows, not read
// already), or TO: whether a capped list left anything out (#657). It stops at that one, so a long list
// costs a call or two and only hidden rows are gone through.
static int next_shown(AtspiAccessible *a, int from, int to) {
    for (int i = from; i < to; i++) {
        if (deadline_at && now() > deadline_at) { late = 1; return i; }
        GError *e = NULL;
        AtspiAccessible *c = atspi_accessible_get_child_at_index(a, i, &e);
        int no = no_answer(e);
        g_clear_error(&e);
        if (no) { stalled = 1; return i; }
        if (!c) continue;
        char *k = seen_key(c);
        int shown = !(k && g_hash_table_contains(seen, k));
        g_free(k);
        if (shown) {
            AtspiStateSet *ss = atspi_accessible_get_state_set(c);
            if (is_stateless(ss)) {
                char *r = role_of(c);
                shown = !tab_off && leads_to_page(c, r, 0);
                g_free(r);
            }
            if (ss) g_object_unref(ss);
        }
        g_object_unref(c);
        if (shown) return i;
    }
    return to;
}

// Whether TEXT is NAME said again. One that goes on (MORE) is when NAME is as long and begins with what
// was read of it: past that they may differ, so --find still looks through it (walk keeps MORE). A
// shorter name is not it: "Log viewer" of a text that has "Log" and then 4000 newlines.
static int says_name(const char *text, const char *name, int more) {
    if (!more) return !strcmp(text, name);
    if (g_utf8_strlen(name, -1) < FULL) return 0;
    size_t n = strlen(text);
    if (g_str_has_suffix(text, "…")) n -= strlen("…");
    return n && !strncmp(text, name, n);
}

// Walks A; 1 when A was a placeholder document that Chromium replaced while it waited (nothing said
// for it: its parent reads that child again).
static int walk(AtspiAccessible *a, int depth, const char *parent_name, const int *parent_b) {
    was_unshown = 0;
    if (nodes >= BUDGET) { truncated = 1; return 0; }
    if (stalled || tgt.found) return 0;
    if (deadline_at && now() > deadline_at) { late = 1; return 0; }
    if (read_before(a)) return 0;
    nodes++;
    int gone = 0;
    int in_secret = secret;
    char *role = role_of(a), *name = in_secret ? g_strdup("") : name_of(a, full);
    AtspiStateSet *ss = atspi_accessible_get_state_set(a);
#define HAS(st) (ss && atspi_state_set_contains(ss, (st)))
    // A popup's offset (extents) holds for what is under it, and no further; so do --click's hidden
    // and clip.
    int ox = off_x, oy = off_y, was_hidden = hidden, had_clip = have_clip, was_clip[4];
    int had_doc = have_doc, was_doc[4];
    double was_scale = doc_scale;
    int was_secret = secret;
    memcpy(was_clip, clip, sizeof clip);
    memcpy(was_doc, doc_clip, sizeof doc_clip);
    int stateless = is_stateless(ss), unshown = 0;
    int page_above = stateless && depth > 0 && !tab_off && leads_to_page(a, role, 0);
    int was_tab = tab_off;
    if (!strcmp(role, "page tab") && ss && !HAS(ATSPI_STATE_SELECTED)) tab_off = 1;
    int b[4], hasb = extents(a, depth, role, b) && b[2] > 0 && b[3] > 0;
    if (hasb && page_above) page_place(a, b);
    if (hasb && !doc_scale && depth > 0 && !strcmp(role, "document web")) doc_scale = scale_of(b, parent_b);
    int was_combo = under_combo, unclip = 0; // unclip: its own bounds do not cut what is in it
    if (under_combo && in(role, COMBO_LISTS)) {
        under_combo = 0;
        combo_list(a, role, b, hasb);
        if (chromium) unclip = child_count(a) <= SELECT_ROWS;
        else have_clip = 0;
    }
    if (hasb && doc_scale) unscale(b, doc_scale);
    int vis[4], hasvis = 0;
    if (hasb) {
        if (have_clip) hasvis = meet(b, clip, vis);
        else memcpy(vis, b, sizeof vis), hasvis = 1;
        memcpy(clip, vis, sizeof clip);
        have_clip = 1;
    }
    if (unclip) have_clip = 0;
    // GTK 3 has a notebook's page inside its tab, a small label: the tab does not cut what the page holds,
    // nor does a WebKit page's socket, which gives the tab's bounds for its own.
    if (gtk3 && (page_above || !strcmp(role, "page tab"))) have_clip = had_clip, memcpy(clip, was_clip, sizeof clip);
    char *text = NULL, *val = NULL;
    GPtrArray *states = g_ptr_array_new();
    gint n = 0;
    int printed = 0, skip = 0, more = 0; // more: its text goes on past what TEXT has
    char *cval = NULL; // --controls: the control's value, before the line's repeats are dropped

    // --controls lists what tree lists, and says whether it shows as --click weighs it (#597)
    int unseen = depth > 0 && ss && !(HAS(ATSPI_STATE_SHOWING) && HAS(ATSPI_STATE_VISIBLE)) && !page_above;
    if (opt_controls && unseen) hidden = 1;
    if (click) {
        if (unseen) hidden = 1;
    } else if (stateless && depth > 0 && !page_above && !opt_all) skip = unshown = 1;
    // Wholly outside the window (scrolled out of a long page): a shot would not show it either.
    // --controls (and --act) keep it (#597 step 5): listed with in_view false, for --scroll and a
    // press by action, which reach it there.
    else if (depth > 0 && hasb && win_w > 0 && !opt_all && !opt_controls &&
             (b[0] >= win_w || b[1] >= win_h || b[0] + b[2] <= 0 || b[1] + b[3] <= 0)) {
        skip = 1;
    }
    // ...or wholly outside its page's document in view (#552: an iframe's rows past its bottom, at
    // places on the page a click would not reach them). --click's clip has every ancestor's already.
    else if (depth > 0 && hasb && have_doc && !opt_all && !opt_controls && !meet(b, doc_clip, (int[4]){0})) {
        skip = 1;
    }
    if (skip) goto done;
    if (hasb && !strcmp(role, "document web")) {
        if (have_doc) meet(b, was_doc, doc_clip);
        else memcpy(doc_clip, b, sizeof doc_clip);
        have_doc = 1;
    }

    if (!in_secret && !*name && !in(role, CONTAINERS) && strcmp(role, "label")) {
        char *l = label_of(a);
        if (l) g_free(name), name = l;
    }
    val = in_secret || secret_role(role) ? NULL : value_of(a); // (a password field's value is its text: #586)
    if (!val && !in_secret && strcmp(role, "combo box") == 0) val = combo_choice(a);
    if (!val && !in_secret && strcmp(role, "combo box") == 0) val = combo_shown(a, 0);
    text = in_secret ? g_strdup("") : text_of(a, role, HAS(ATSPI_STATE_EDITABLE), &more);
    if (opt_controls) cval = val ? g_strdup(val) : *text ? g_strdup(text) : NULL;
    if (val && strcmp(val, name) == 0) g_clear_pointer(&val, g_free);
    if (says_name(text, name, more)) *text = 0;
    for (size_t i = 0; i < G_N_ELEMENTS(SHOWN); i++)
        if (HAS(SHOWN[i].st)) g_ptr_array_add(states, (gpointer)SHOWN[i].word);
    if (HAS(ATSPI_STATE_CHECKABLE) && !HAS(ATSPI_STATE_CHECKED) && in(role, CHECKABLE))
        g_ptr_array_add(states, "unchecked");
    if (ss && !HAS(ATSPI_STATE_SENSITIVE) && !HAS(ATSPI_STATE_ENABLED)) g_ptr_array_add(states, "disabled");
    // An empty field's hint (#544): GTK's and Gecko's placeholder-text attribute, its name when it
    // has none, said as such (Chromium names the field after it already).
    if (!in_secret && !*name && !*text && HAS(ATSPI_STATE_EDITABLE)) {
        char *ph = attribute_of(a, "placeholder-text");
        if (ph && *ph) {
            g_free(name);
            name = clean(ph, full);
            g_ptr_array_add(states, "placeholder");
        }
        g_free(ph);
    }
    int before = noreply;
    noreply = 0;
    n = child_count(a);
    if (noreply) stalled = 1;
    noreply |= before;
    if (n < 0) n = 0;
    // Chromium's page document that reads empty with no bounds is a placeholder: the one a Chromium
    // started without --force-renderer-accessibility shows once its frame's attributes woke it, which
    // turns defunct about 0.1 s later as the page's own document takes its place (#544; an empty
    // iframe's document has bounds). Waited for, PLACEHOLDER_WAIT in all and within the deadline.
    if (chromium && n == 0 && !hasb && depth > 0 && !strcmp(role, "document web")) {
        // (past the deadline already or in the wait: the page's own document was not read)
        while (placeholder_wait < PLACEHOLDER_WAIT && !stalled && !(deadline_at && now() > deadline_at)) {
            double t = now();
            g_usleep(50000);
            placeholder_wait += now() - t;
            n = child_count(a);
            if (n > 0) break;
            if (defunct(a)) {
                char *k = seen_key(a);
                if (k) g_hash_table_remove(seen, k);
                g_free(k);
                gone = 1, nodes--;
                goto done;
            }
        }
        if (n < 0) n = 0;
        if (n == 0 && deadline_at && now() > deadline_at) late = 1;
    }
    if (!strcmp(role, "document web")) saw_document = 1;

    if (!opt_all && !in_secret && !*name && !*text && n == 1 &&
        (!strcmp(role, "list item") || !strcmp(role, "table cell") || !strcmp(role, "menu item"))) {
        // An unnamed row whose one child is its label: named after it.
        AtspiAccessible *ch = child_at(a, 0);
        if (ch) {
            char *cr = role_of(ch);
            if (!strcmp(cr, "label") && child_count(ch) == 0) {
                g_free(name);
                name = name_of(ch, full);
                n = 0;
            }
            g_free(cr);
            g_object_unref(ch);
        }
    }
    // An anonymous container with no children that does something when clicked (#544: a web page's
    // div with a click handler, an icon) is kept, said clickable: Chromium puts doDefault and
    // showContextMenu on nearly every node, so only an action beyond those counts.
    if (!*name && !val && !*text && states->len == 0 && n == 0 && hasb && in(role, CONTAINERS) && clickable(a))
        g_ptr_array_add(states, "clickable");
    int anon = !*name && !val && !*text && states->len == 0;
    printed = opt_all || depth == 0 || !(anon && in(role, CONTAINERS));
    if (printed && !opt_all && depth > 0 && *name && !strcmp(name, parent_name) && !val && !*text &&
        states->len == 0 && n)
        printed = 0; // a wrapper repeating its parent's name (an icon's section, a button's)
    if (!opt_all && (!strcmp(role, "label") || !strcmp(role, "static")) && *name && !n) {
        // A button's own label, a paragraph's runs of text: the parent already says it.
        char *bare = g_strdup(name);
        size_t l = strlen(bare);
        if (l >= 3 && !strcmp(bare + l - 3, "…")) bare[l - 3] = 0;
        int dup = !strcmp(name, parent_name) || strstr(parent_name, bare) != NULL;
        g_free(bare);
        // (a text that is not its name, or a long one, may hold what --find looks for: 0 from --absent)
        if (dup && *parent_name && !(find && *text) && !((find || opt_past) && more)) {
            // (its parent may be one --texts does not say: a group box and the label of its title)
            if (opt_texts) g_free(emit_text(a, depth, role, name, text, more, hasb ? b : NULL, hasvis));
            goto done;
        }
    }

    int is_ctl = opt_controls && depth > 0 &&
                 ctl_is_control(role, HAS(ATSPI_STATE_EDITABLE), HAS(ATSPI_STATE_SELECTABLE), HAS(ATSPI_STATE_FOCUSABLE));
    // A combo box's own parts are not controls; its options only while open or shown (#597 step 6).
    int combo = is_ctl ? combo_above() : 0;
    int typable = HAS(ATSPI_STATE_EDITABLE) && !HAS(ATSPI_STATE_READ_ONLY) &&
                  !(ss && !HAS(ATSPI_STATE_SENSITIVE) && !HAS(ATSPI_STATE_ENABLED));
    if (combo && ctl_combo_part(role, typable, combo & COMBO_EDITABLE,
                                (combo & COMBO_OPEN) || (!hidden && HAS(ATSPI_STATE_SHOWING) && HAS(ATSPI_STATE_VISIBLE))))
        is_ctl = 0;
    if (act_verb != VERB_NONE && depth > 0 && is_target(a)) {
        // (--act: there, but no control now)
        if (!is_ctl) keep_target(a, 2, role, name, hasb ? b : NULL, !hidden && hasvis ? vis : NULL);
    } else if (act_verb != VERB_NONE) {
        is_ctl = 0;
    }
    if (is_ctl)
        emit_control(a, role, name, cval, states, hasb ? b : NULL, !hidden && hasvis ? vis : NULL,
                     ss && !HAS(ATSPI_STATE_SENSITIVE) && !HAS(ATSPI_STATE_ENABLED));
    char *says = opt_texts && !is_ctl && printed ? emit_text(a, depth, role, name, text, more, hasb ? b : NULL, hasvis) : NULL;
    int anc_pushed = 0;
    if (opt_controls && anc_n < MAX_DEPTH) {
        anc[anc_n].a = a, anc[anc_n].role = role, anc[anc_n].name = name, anc[anc_n].in = NULL, anc[anc_n].in_done = 0;
        anc[anc_n].combo = 0, anc[anc_n].ctl = is_ctl, anc[anc_n].says = says;
        if (depth > 0 && !strcmp(role, "combo box")) {
            int open = HAS(ATSPI_STATE_EXPANDED);
            AtspiAccessible *tb = open ? NULL : toggle_child(a, 0);
            if (tb) {
                AtspiStateSet *ts = atspi_accessible_get_state_set(tb);
                open = ts && atspi_state_set_contains(ts, ATSPI_STATE_EXPANDED);
                if (ts) g_object_unref(ts);
                g_object_unref(tb);
            }
            anc[anc_n].combo = 1 | (HAS(ATSPI_STATE_EDITABLE) ? COMBO_EDITABLE : 0) | (open ? COMBO_OPEN : 0);
        }
        if (is_ctl && row_words) anc[anc_n].says = row_words, row_words = NULL; // (never both: a control says none)
        anc_n++, anc_pushed = 1;
    }
    int pushed = 0, name_cut = 0;
    if (printed && said) {
        if (*name) g_hash_table_add(said, g_utf8_casefold(name, -1));
        if (*text) g_hash_table_add(said, g_utf8_casefold(text, -1));
    }
    if (printed) {
        if (click) hit(role, name, text, val, states, hasb ? b : NULL, hasvis ? vis : NULL,
                       ss && !HAS(ATSPI_STATE_SENSITIVE) && !HAS(ATSPI_STATE_ENABLED));
        else if (!opt_controls) name_cut = emit(path_n, role, name, text, val, states, hasb ? b : NULL, more ? a : NULL);
        // Popped below only when pushed here: past MAX_DEPTH a pop would free an ancestor's slot.
        if (path_n < MAX_DEPTH) {
            char *shown = cut(name, NAME_W);
            path_cut[path_n] = !name_cut && longer(name, NAME_W);
            path[path_n] = *name ? g_strdup_printf("%s \"%s\"", role, shown) : g_strdup(role);
            g_free(shown);
            shown = cut(name, FULL);
            path_full[path_n++] = *name ? g_strdup_printf("%s \"%s\"", role, shown) : g_strdup(role);
            g_free(shown);
            pushed = 1;
        }
    }
    if (secret_role(role)) secret = 1; // (for what is under it; the field itself is said above)
    int dlg_here = 0;
    if (click && depth > 0 && hasb && ss && HAS(ATSPI_STATE_SHOWING) &&
        (!strcmp(role, "alert") || !strcmp(role, "dialog")) && ndlg < DLG_MAX) {
        memcpy(dlg_b[ndlg], b, sizeof b);
        dlg_line[ndlg++] = *name ? g_strdup_printf("%s \"%s\"", role, name) : g_strdup(role);
        in_dlg++, dlg_here = 1;
    }
    if (!strcmp(role, "combo box")) under_combo = 1;
    int cap = MIN(n, MAX_CHILDREN), rows = 0;
    int most = !opt_all && !opt_json && !find && !click && !opt_controls ? LIST_CAP : cap;
    int i = 0;
    for (; i < cap && rows < most && nodes < BUDGET && !stalled && !late && !tgt.found; i++) {
        GError *e = NULL;
        AtspiAccessible *ch = atspi_accessible_get_child_at_index(a, i, &e);
        if (no_answer(e)) stalled = 1;
        g_clear_error(&e);
        rows++;
        if (!ch) continue;
        // (a placeholder replaced: its parent's child I again, the page's document now)
        for (int again = 0; walk(ch, depth + 1, printed ? (*name ? name : text) : parent_name, hasb ? b : NULL) && again < 3; again++) {
            g_object_unref(ch);
            if (!(ch = child_at(a, i))) break;
        }
        if (was_unshown && most == LIST_CAP && hidden_left > 0) hidden_left--, rows--, nodes--;
        was_unshown = 0;
        if (ch) g_object_unref(ch);
    }
    // The budget spent with children left: walk is never entered for them, so it is said here (#603).
    if (nodes >= BUDGET && i < cap && !tgt.found) truncated = 1;
    // (the rows not showing on the way to the first left out are not counted; those after it are not looked at)
    int left = most == LIST_CAP && rows >= most && i < cap && !stalled && !late && nodes < BUDGET ? next_shown(a, i, cap) : cap;
    if (left < cap && !stalled && !late) {
        for (int i = 0; i < path_n; i++) g_string_append(out, "  ");
        g_string_append_printf(out, "[+%d more: tree --find TEXT, or --all, reads them]\n", n - left);
        cut_lists++, cut_rows += n - left;
    } else if (n > MAX_CHILDREN && (most != LIST_CAP || (!stalled && !late))) {
        truncated = 1; // (its children past those: no read has them)
    }
    if (dlg_here) in_dlg--;
    if (anc_pushed) {
        anc_n--;
        g_free(anc[anc_n].in);
        g_free(anc[anc_n].says);
    } else {
        g_free(says);
    }
    if (pushed) {
        path_n--;
        g_free(path[path_n]);
        g_free(path_full[path_n]);
    }
done:
#undef HAS
    off_x = ox, off_y = oy, hidden = was_hidden, have_clip = had_clip, have_doc = had_doc, doc_scale = was_scale;
    secret = was_secret, under_combo = was_combo, tab_off = was_tab;
    was_unshown = unshown;
    memcpy(clip, was_clip, sizeof clip);
    memcpy(doc_clip, was_doc, sizeof doc_clip);
    g_ptr_array_free(states, TRUE);
    if (ss) g_object_unref(ss);
    g_free(role);
    g_free(name);
    g_free(text);
    g_free(val);
    g_free(cval);
    return gone;
}

// at-spi2-core 2.61 and later have no org.a11y.Status.ScreenReaderEnabled (its bus launcher's
// IsEnabled rework): then AccessKit before 0.22 never registers, whatever tree does.
static int no_sre;

// Whether PID is a Chromium or Electron browser process: one of its threads is Chrome_IOThread (both
// name it so). Without --force-renderer-accessibility, one started while IsEnabled was off never joins
// the bus (Chromium 155, finding 597), and one started after that joins with its frame only.
static int chromium_like(long pid) {
    char dir[64];
    snprintf(dir, sizeof dir, "/proc/%ld/task", pid);
    GDir *d = g_dir_open(dir, 0, NULL);
    if (!d) return 0;
    int hit = 0;
    for (const char *t; !hit && (t = g_dir_read_name(d));) {
        char *f = g_strdup_printf("%s/%s/comm", dir, t), *comm = NULL;
        if (g_file_get_contents(f, &comm, NULL, NULL)) hit = !strcmp(g_strchomp(comm), "Chrome_IOThread");
        g_free(comm);
        g_free(f);
    }
    g_dir_close(d);
    return hit;
}

// Whether PID's command line has --force-renderer-accessibility (#551): Chromium rewrites its own
// cmdline as one line of all its words, so the flag is looked for anywhere in it.
static int has_a11y_flag(long pid) {
    char f[64];
    snprintf(f, sizeof f, "/proc/%ld/cmdline", pid);
    char *cl = NULL;
    gsize n = 0;
    if (!g_file_get_contents(f, &cl, &n, NULL)) return 0;
    static const char FLAG[] = "--force-renderer-accessibility";
    int hit = n >= sizeof FLAG - 1 && memmem(cl, n, FLAG, sizeof FLAG - 1) != NULL;
    g_free(cl);
    return hit;
}

// The box's a11y bus answers (at-spi-bus-launcher on its session bus); and IsEnabled set true.
// Returns -1 without a bus, else whether IsEnabled or ScreenReaderEnabled was off (and is on now).
static int a11y_bus(void) {
    GError *e = NULL;
    GDBusConnection *c = g_bus_get_sync(G_BUS_TYPE_SESSION, NULL, &e);
    if (!c) {
        fprintf(stderr, "omabox-tree: no session bus (%s)\n", e->message);
        g_clear_error(&e);
        return -1;
    }
    GVariant *r = g_dbus_connection_call_sync(c, "org.a11y.Bus", "/org/a11y/bus", "org.a11y.Bus", "GetAddress", NULL,
                                              G_VARIANT_TYPE("(s)"), G_DBUS_CALL_FLAGS_NONE, 5000, NULL, &e);
    if (!r) {
        fprintf(stderr, "omabox-tree: the box has no accessibility bus (%s)\n", e->message);
        g_clear_error(&e);
        g_object_unref(c);
        return -1;
    }
    const char *addr;
    g_variant_get(r, "(&s)", &addr);
    int none = !*addr;
    g_variant_unref(r);
    if (none) {
        fprintf(stderr, "omabox-tree: the box has no accessibility bus (an empty address)\n");
        g_object_unref(c);
        return -1;
    }
    // IsEnabled for Qt (and AccessKit from 0.22 on); ScreenReaderEnabled for AccessKit before 0.22
    // (eframe 0.36 and older egui apps), which watches only that (#237).
    static const char *const PROPS[] = {"IsEnabled", "ScreenReaderEnabled"};
    static const char *const WHO[] = {"Qt apps", "older egui/winit (AccessKit) apps"};
    int was_off = 0;
    for (size_t k = 0; k < G_N_ELEMENTS(PROPS); k++) {
        int off = 1;
        r = g_dbus_connection_call_sync(c, "org.a11y.Bus", "/org/a11y/bus", "org.freedesktop.DBus.Properties", "Get",
                                        g_variant_new("(ss)", "org.a11y.Status", PROPS[k]), G_VARIANT_TYPE("(v)"),
                                        G_DBUS_CALL_FLAGS_NONE, 5000, NULL, &e);
        // A property the launcher does not have (GDBus answers InvalidArgs "No such property"): not one
        // to set. Any other error: try to set it, and say so if that fails too.
        if (!r && k == 1 && g_error_matches(e, G_DBUS_ERROR, G_DBUS_ERROR_INVALID_ARGS) && strstr(e->message, "No such property")) {
            g_clear_error(&e);
            no_sre = 1;
            continue;
        }
        g_clear_error(&e);
        if (r) {
            GVariant *v;
            g_variant_get(r, "(v)", &v);
            if (g_variant_is_of_type(v, G_VARIANT_TYPE_BOOLEAN) && g_variant_get_boolean(v)) off = 0;
            g_variant_unref(v);
            g_variant_unref(r);
        }
        if (!off) continue;
        r = g_dbus_connection_call_sync(c, "org.a11y.Bus", "/org/a11y/bus", "org.freedesktop.DBus.Properties", "Set",
                                        g_variant_new("(ssv)", "org.a11y.Status", PROPS[k], g_variant_new_boolean(TRUE)),
                                        NULL, G_DBUS_CALL_FLAGS_NONE, 5000, NULL, &e);
        if (!r) {
            fprintf(stderr, "omabox-tree: could not set org.a11y.Status.%s (%s): %s will have no tree\n", PROPS[k], e->message, WHO[k]);
            g_clear_error(&e);
        } else {
            g_variant_unref(r);
            was_off = 1;
        }
    }
    g_object_unref(c);
    return was_off;
}

// PID's applications on the a11y bus: those with something under them (Qt leaves the application it
// registered before IsEnabled, empty, beside the one it registers after). *any: one with PID at all.
static GPtrArray *apps_of(guint pid, int *any, char **toolkit) {
    GPtrArray *found = g_ptr_array_new_with_free_func(g_object_unref);
    AtspiAccessible *desk = atspi_get_desktop(0);
    gint n = child_count(desk);
    for (int i = 0; i < n; i++) {
        AtspiAccessible *app = child_at(desk, i);
        if (!app) continue;
        GError *e = NULL;
        guint p = atspi_accessible_get_process_id(app, &e);
        if (!e && p == pid) {
            *any = 1;
            if (toolkit && !*toolkit) *toolkit = atspi_accessible_get_toolkit_name(app, NULL);
            if (child_count(app) > 0) { g_ptr_array_add(found, app); app = NULL; }
        }
        g_clear_error(&e);
        if (app) g_object_unref(app);
    }
    g_object_unref(desk);
    return found;
}

// The window's app read over a connection of its own, off the bus: a GTK 3 window's tree takes half the time
// (#708, finding 981). libatspi would do it by itself, but asks every application on the bus for its address,
// and Qt ones warn of that in their own logs (#667): it is turned off (main), and only the app read is asked.
static void own_line(AtspiApplication *app) {
    DBusConnection *bus = atspi_get_a11y_bus(), *c;
    if (!bus || !app || app->bus != bus) return;
    DBusMessage *m = dbus_message_new_method_call(app->bus_name, "/org/a11y/atspi/accessible/root", "org.a11y.atspi.Application",
                                                  "GetApplicationBusAddress");
    DBusMessage *r = dbus_connection_send_with_reply_and_block(bus, m, call_ms, NULL);
    dbus_message_unref(m);
    if (!r) return;
    const char *at;
    if (dbus_message_get_args(r, NULL, DBUS_TYPE_STRING, &at, DBUS_TYPE_INVALID) && *at && (c = dbus_connection_open_private(at, NULL))) {
        atspi_dbus_connection_setup_with_g_main(c, g_main_context_default());
        dbus_connection_unref(app->bus);
        app->bus = c; // (closed with the app, by libatspi)
    }
    dbus_message_unref(r);
}

// libatspi's "AT-SPI: Error in GetItems ... Unknown object '/org/a11y/atspi/cache'" on every read of an
// app without the cache object (AccessKit before 0.22), whose tree reads fine without it: dropped. Any
// other dbind message passes on. Its log domain is "atspi" from at-spi2-core 2.61, "dbind" before.
static void dbind_log(const gchar *d, GLogLevelFlags l, const gchar *m, gpointer u) {
    if (m && strstr(m, "Unknown object '/org/a11y/atspi/cache'")) return;
    if (no_reply_text(m)) noreply = 1;
    g_log_default_handler(d, l, m, u);
}

// What libatspi, GLib and GDBus log (warnings about one app's objects, while the window read fine)
// is held here and printed only when the run fails: on a tree that was read it was a stray line in
// omabox tree's output (finding 349). An error (it aborts) goes out at once.
struct held_log { GLogLevelFlags level; gchar *domain, *message; };
static GArray *glog;
static GLogWriterOutput glog_writer(GLogLevelFlags l, const GLogField *f, gsize n, gpointer u) {
    (void)u;
    if (l & G_LOG_LEVEL_ERROR) return g_log_writer_standard_streams(l, f, n, NULL);
    const char *domain = NULL, *message = NULL;
    for (gsize i = 0; i < n; i++) {
        if (!strcmp(f[i].key, "GLIB_DOMAIN")) domain = f[i].value;
        else if (!strcmp(f[i].key, "MESSAGE")) message = f[i].value;
    }
    if (no_reply_text(message)) noreply = 1;
    if (g_log_writer_default_would_drop(l, domain)) return G_LOG_WRITER_HANDLED;   // debug, unless G_MESSAGES_DEBUG
    if (!glog) glog = g_array_new(FALSE, FALSE, sizeof(struct held_log));
    struct held_log h = {l, g_strdup(domain), g_strdup(message)};
    g_array_append_val(glog, h);
    return G_LOG_WRITER_HANDLED;
}
// The held messages, as GLib would have printed them.
static void glog_flush(void) {
    for (guint i = 0; glog && i < glog->len; i++) {
        struct held_log *h = &g_array_index(glog, struct held_log, i);
        GLogField f[2] = {{"MESSAGE", h->message ? h->message : "", -1}, {"GLIB_DOMAIN", h->domain, -1}};
        g_log_writer_standard_streams(h->level, f, h->domain ? 2 : 1, NULL);
    }
}

static double now(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return ts.tv_sec + ts.tv_nsec / 1e9;
}

// A frame's size, for --layer and the only frame of a window's application.
static int frame_size(AtspiAccessible *f, int *w, int *h) {
    int b[4];
    if (!extents_in(f, ATSPI_COORD_TYPE_WINDOW, b)) return 0;
    *w = b[2], *h = b[3];
    return 1;
}

// Whether a frame is active (has the keyboard), for --layer and windows of one title.
static int is_active(AtspiAccessible *f) {
    atspi_accessible_clear_cache_single(f);
    AtspiStateSet *ss = atspi_accessible_get_state_set(f);
    int r = ss && atspi_state_set_contains(ss, ATSPI_STATE_ACTIVE);
    if (ss) g_object_unref(ss);
    return r;
}

// The one frame of C that is active, else -1 (none, or several). Read until two reads 60 ms apart agree:
// an app told of a new focus a moment ago may not have taken it in yet. One is due (Hyprland has one of
// these windows active), so none is believed only after a third of a second.
static int sole_active(GPtrArray *c) {
    int was = -2;
    for (int k = 0; k < 8; k++) {
        int act = 0, at = -1;
        for (guint i = 0; i < c->len; i++)
            if (is_active(c->pdata[i])) act++, at = (int)i;
        if (act != 1) at = -1;
        if (at == was && (at >= 0 || k >= 6)) return at;
        was = at;
        g_usleep(60000);
    }
    return -1;
}

// Whether a menu or a list is open in GTK 4 window F: its popup takes the keyboard, which makes F ACTIVE
// though Hyprland's active window is still another (#700, finding 980). GTK 4 puts a popup under the widget
// it belongs to and says of it only its role and its place: a menu, or a thing beside its parent rather
// than in it (what is scrolled out of view still crosses its parent). LEFT: the nodes to look at.
// 1 open, 0 not, -1 not known (cut short).
static int popup_in(AtspiAccessible *a, const int in[4], int *left) {
    gint n = child_count(a);
    for (int i = 0; i < n; i++) {
        if ((*left)-- <= 0 || stalled || (deadline_at && now() > deadline_at)) return -1;
        AtspiAccessible *c = child_at(a, i);
        if (!c) continue;
        int b[4], r = 0;
        AtspiStateSet *ss = atspi_accessible_get_state_set(c);
        if (ss && atspi_state_set_contains(ss, ATSPI_STATE_SHOWING)) {
            int placed = extents_in(c, ATSPI_COORD_TYPE_WINDOW, b) && b[2] > 0 && b[3] > 0;
            // (a popup's shadow reaches a few pixels over its parent)
            if (atspi_accessible_get_role(c, NULL) == ATSPI_ROLE_MENU) r = 1;
            else if (placed && in[2] > 0 && in[3] > 0)
                r = MIN(b[0] + b[2], in[0] + in[2]) - MAX(b[0], in[0]) <= 8 && in[2] > 16 && b[2] > 16 ? 1
                  : MIN(b[1] + b[3], in[1] + in[3]) - MAX(b[1], in[1]) <= 8 && in[3] > 16 && b[3] > 16 ? 1 : 0;
            if (!r) r = popup_in(c, placed ? b : in, left);
        }
        if (ss) g_object_unref(ss);
        g_object_unref(c);
        if (r) return r;
    }
    return 0;
}
static int popup_open(AtspiAccessible *f) {
    char *kit = atspi_accessible_get_toolkit_name(f, NULL), *v = atspi_accessible_get_toolkit_version(f, NULL);
    int gtk4 = kit && !strcmp(kit, "GTK") && !(v && *v == '3'), b[4] = {0, 0, 0, 0}, left = 20000;
    g_free(kit);
    g_free(v);
    if (!gtk4) return 0;
    extents_in(f, ATSPI_COORD_TYPE_WINDOW, b);
    return popup_in(f, b, &left);
}

// Which frame each window of several with one title was told to be, "ADDRESS BUS PATH" a line, the last of an
// address the one that counts ("-": none any more): neither changes while the window lives, and once a menu
// is open in one of them the active state no longer tells (popup_open).
static char *told_file(void) {
    const char *rt = getenv("XDG_RUNTIME_DIR");
    return rt && address && *address ? g_build_filename(rt, "omabox-tree.told", NULL) : NULL;
}
static char *told_read(void) {
    char *file = told_file(), *all = NULL, *id = NULL;
    if (file) g_file_get_contents(file, &all, NULL, NULL);
    char **ls = g_strsplit(all ? all : "", "\n", -1);
    size_t n = file ? strlen(address) : 0;
    for (char **l = ls; file && *l; l++)
        if (!strncmp(*l, address, n) && (*l)[n] == ' ') g_free(id), id = g_strdup(*l + n + 1);
    g_strfreev(ls);
    g_free(all);
    g_free(file);
    return id;
}
static void told_write(const char *id) {
    char *file = told_file(), *was = told_read();
    int fd = file && id && g_strcmp0(id, was) ? open(file, O_WRONLY | O_CREAT | O_APPEND | O_CLOEXEC | O_NOFOLLOW, 0600) : -1;
    if (fd >= 0) {
        char *l = g_strdup_printf("%s %s\n", address, id);
        if (write(fd, l, strlen(l)) < 0) {} // (not kept: told anew the next time)
        g_free(l);
        close(fd);
    }
    g_free(file);
    g_free(was);
}

static int near_size(int w, int h) { return abs(w - win_w) <= 2 && abs(h - win_h) <= 2; }

// Several windows or frames have TITLE (#700): which of the frames C is the window's, or -1, said. By
// size, when one frame has it and Hyprland has no other window of TITLE that size (PEERS, its other
// ones: "WxH" each, "*" after the active one); else by which is active, unless a menu is open there. One
// told before is the same still. Never a guess: what is read here is pressed.
static int frame_of_several(GPtrArray *c, const char *title) {
    int all = 1, same = 1, peer_active = 0;
    char **ps = g_strsplit(peers ? peers : "", " ", -1);
    for (char **p = ps; *p; p++) {
        int w, h;
        if (sscanf(*p, "%dx%d", &w, &h) != 2) continue;
        all++, same += near_size(w, h);
        if (strchr(*p, '*')) peer_active = 1 + near_size(w, h);
    }
    g_strfreev(ps);
    // Frames the app does not show are no window of Hyprland's: left out when that leaves one a window.
    int shown = 0;
    gboolean *on = g_new0(gboolean, c->len);
    for (guint i = 0; i < c->len; i++) {
        AtspiStateSet *ss = atspi_accessible_get_state_set(c->pdata[i]);
        on[i] = ss && atspi_state_set_contains(ss, ATSPI_STATE_SHOWING);
        if (ss) g_object_unref(ss);
        shown += on[i];
    }
    if (shown == all)
        for (int i = (int)c->len - 1; i >= 0; i--)
            if (!on[i]) g_ptr_array_remove_index(c, i);
    g_free(on);
    if (all == 1 && c->len == 1) return 0;

    // (a frame that does not say its size may be the one)
    int fits = 0, fit = -1, other = -1;
    gboolean *is = g_new0(gboolean, c->len);
    for (guint i = 0; i < c->len; i++) {
        int w, h;
        if (win_w > 0 && frame_size(c->pdata[i], &w, &h) && !near_size(w, h)) continue;
        is[i] = TRUE, fits++, fit = (int)i;
    }
    int due = active_hint == 1 || peer_active, act = due ? sole_active(c) : -1, at = -1, menu = 0, before = -1;
    char *told = told_read();
    for (guint i = 0; told && i < c->len; i++) {
        char *id = seen_key(c->pdata[i]);
        if (id && !strcmp(id, told)) before = (int)i;
        g_free(id);
    }
    if (act >= 0 && !(before >= 0 && (act == before) == (active_hint == 1))) {
        menu = popup_open(c->pdata[act]);
        if (menu) act = -1;
    }
    if (before >= 0) {
        // (the active state says another: one of the two was told wrong, so neither counts now)
        if (act < 0 || (active_hint == 1 ? act == before : act != before)) at = before;
        else told_write("-");
    } else if (fits == 1 && same == 1) {
        // (the two ways to tell must not disagree: a size on its way to the app)
        if (act < 0 || (act == fit) == (active_hint == 1)) at = fit;
    } else if (active_hint == 1) {
        if (act >= 0 && (is[act] || !fits)) at = act;
    } else if (peer_active == 2 && fits == 2 && same == 2 && act >= 0 && is[act]) {
        // Two of them, and the other one is active.
        for (guint i = 0; i < c->len; i++)
            if (is[i] && (int)i != act) other = (int)i;
        at = other;
    }
    g_free(told);
    g_free(is);
    if (at >= 0) {
        char *id = seen_key(c->pdata[at]);
        told_write(id);
        g_free(id);
    } else {
        fprintf(stderr, "its application has %d window%s titled \"%s\", %d of them %dx%d as this one, and publishes %u with that name: "
                        "which one it is cannot be told", all, all == 1 ? "" : "s", title, same, win_w, win_h, c->len);
        fputs(menu > 0 ? " while a menu or a list is open in one of them: close it first (omabox keys Escape), then focus the window\n"
              : menu < 0 ? ": looking for an open menu in the active one took too long: give it a size of its own (omabox window --size)\n"
              : active_hint == 1 ? ", though it is the active one, as its application does not say so (yet): try again, or focus another window "
                                   "and then this one, or give it a size of its own (omabox window --size)\n"
              : ": focus the window first\n", stderr);
    }
    return at;
}

// The window: the frame named TITLE, when one is and no other window of the app has that title
// (else frame_of_several); else one whose name and TITLE hold each other; else the only one,
// when it is the window's size (2 px either way, for rounding) and no other window of the app is.
// Into *win, else says why and returns the exit code.
static int window_frame(GPtrArray *apps, const char *title, AtspiAccessible **win_out) {
    AtspiAccessible *win = NULL, *loose = NULL;
    int frames = 0, loose_n = 0;
    GPtrArray *named = g_ptr_array_new_with_free_func(g_object_unref);
    GString *names = g_string_new(NULL);
    for (guint i = 0; i < apps->len; i++) {
        AtspiAccessible *app = apps->pdata[i];
        gint n = child_count(app);
        for (int j = 0; j < MIN(n, 200); j++) {
            AtspiAccessible *f = child_at(app, j);
            if (!f) continue;
            char *raw = atspi_accessible_get_name(f, NULL), *nm = raw ? raw : g_strdup("");
            frames++;
            g_string_append_printf(names, "%s\"%s\"", names->len ? ", " : "", nm);
            if (title && !strcmp(nm, title)) g_ptr_array_add(named, g_object_ref(f));
            else if (title && *nm && (strstr(title, nm) || strstr(nm, title))) {
                if (!loose) loose = g_object_ref(f);
                loose_n++;
            }
            if (!loose && !title) loose = g_object_ref(f), loose_n = 1;
            g_free(nm);
            g_object_unref(f);
        }
    }
    if (!named->len && loose_n == 1) g_ptr_array_add(named, g_object_ref(loose));
    if (named->len) {
        int at = named->len > 1 || (peers && *peers) ? frame_of_several(named, title ? title : "") : 0;
        if (at >= 0) win = g_object_ref(named->pdata[at]);
    }
    int untold = named->len && !win;
    g_ptr_array_unref(named);
    if (untold) {
        if (loose) g_object_unref(loose);
        g_string_free(names, TRUE);
        return 6;
    }
    if (!win && frames == 1 && apps->len == 1) {
        AtspiAccessible *f = child_at(apps->pdata[0], 0);
        int w, h, rc = 0;
        if (f && win_w > 0 && frame_size(f, &w, &h) && (abs(w - win_w) > 2 || abs(h - win_h) > 2)) {
            fprintf(stderr, "no accessibility tree for this window: its application publishes one window, %s %dx%d, and this "
                    "one is %dx%d (its other windows are not on the accessibility bus)\n", names->str, w, h, win_w, win_h);
            rc = 7;
        } else if (f && twins > 0) {
            fprintf(stderr, "its application publishes one window, %s, and %d of its windows are this one's size, %dx%d: "
                    "which one it is cannot be told\n", names->str, twins + 1, win_w, win_h);
            rc = 6;
        }
        if (rc) {
            if (loose) g_object_unref(loose);
            g_object_unref(f);
            g_string_free(names, TRUE);
            return rc;
        }
        win = f;
    }
    if (loose) g_object_unref(loose);
    if (!win) {
        fprintf(stderr, "no accessibility tree for the window \"%s\": its application's windows are %s\n", title ? title : "",
                names->str);
        g_string_free(names, TRUE);
        return 3;
    }
    g_string_free(names, TRUE);
    *win_out = win;
    return 0;
}

// Why layer_frame found no frame to read (its words, said only when no text is read instead).
static GString *frame_why;

// --layer's text (#467): the window tools/qtext names for the layer, and what it draws as text.
struct qitem { int b[4], cut; char *text; }; // cut: part of it is outside what shows it
static struct { int w, h, active; char *ns; GArray *items; } qwin;
enum { QT_NONE, QT_NOWIN, QT_TIED, QT_OK };
static char *qt_why; // why there is no text (QT_NONE, QT_NOWIN, QT_TIED)

// PID's answer on its socket, NULL (and qt_why) without one: not started with the library (a program
// share/shell.sh does not preload it into), not a Qt Quick program, or one from before it.
static char *qtext_ask(long pid) {
    const char *rt = getenv("XDG_RUNTIME_DIR");
    char *path = g_strdup_printf("%s/omabox-qtext/%ld", rt && *rt ? rt : "/run/user/0", pid);
    struct sockaddr_un a = {.sun_family = AF_UNIX};
    int fd = -1;
    if (strlen(path) < sizeof a.sun_path) {
        strcpy(a.sun_path, path);
        fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    }
    g_free(path);
    if (fd >= 0 && connect(fd, (struct sockaddr *)&a, sizeof a) < 0) close(fd), fd = -1;
    if (fd < 0) {
        // (#569: whether the reader is in it, from its environment: in it but no answer is a program
        // with no Qt Quick, or one from before the reader; not in it, what is started with it)
        char *env = NULL, *f = g_strdup_printf("/proc/%ld/environ", pid);
        gsize len = 0;
        int in_it = 0;
        if (g_file_get_contents(f, &env, &len, NULL))
            for (gsize i = 0; i < len; i += strlen(env + i) + 1)
                if (!strncmp(env + i, "LD_PRELOAD=", 11) && strstr(env + i, "omabox-qtext")) in_it = 1;
        g_free(env);
        g_free(f);
        qt_why = in_it ? g_strdup_printf("its text is not read either: pid %ld has omabox's text reader but does not "
                                         "answer (not a Qt Quick program, or an omabox older than the reader started it)",
                                         pid)
                       : g_strdup_printf("its text is not read either: pid %ld was not started with omabox's text reader, "
                                         "which a box preloads into Omarchy's shell and into a --shell or desk shell that "
                                         "runs Quickshell (qs, quickshell, or a desk profile marked `qt yes`); for another "
                                         "Qt Quick program, put LD_PRELOAD=/opt/omabox/bin/omabox-qtext in its command",
                                         pid);
        return NULL;
    }
    struct timeval tv = {3, 0};
    setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof tv);
    GString *g = g_string_new(NULL);
    char buf[65536];
    for (ssize_t n; (n = read(fd, buf, sizeof buf)) != 0;) {
        if (n < 0) {
            if (errno == EINTR) continue;
            break;
        }
        g_string_append_len(g, buf, n);
        if (g->len > (gsize)64 << 20) break;
    }
    close(fd);
    return g_string_free(g, FALSE);
}

// Reads PID's windows and picks the layer's into qwin: by --namespace, else by --size (and --active).
static int qtext_load(long pid) {
    char *ans = qtext_ask(pid);
    if (!ans) return QT_NONE;
    char **ls = g_strsplit(ans, "\n", -1);
    g_free(ans);
    int n_ns = 0, n_size = 0, n_active = 0, rc;
    // Two passes: which windows match, then the one taken.
    for (int pass = 0; pass < 2; pass++) {
        int take = 0, want = -1;
        if (pass == 1) {
            if (n_ns == 1) want = 0;
            else if (n_ns == 0 && n_size == 1) want = 1;
            else if (n_ns == 0 && n_size > 1 && active_hint == 1 && n_active == 1) want = 2;
            else break;
        }
        for (char **l = ls; *l; l++) {
            char **f = g_strsplit(*l, "\t", 7);
            guint nf = g_strv_length(f);
            if (nf == 5 && !strcmp(f[0], "window")) {
                int w = atoi(f[1]), h = atoi(f[2]), act = atoi(f[3]);
                int by_ns = layer_ns && *layer_ns && !strcmp(f[4], layer_ns), by_size = w == win_w && h == win_h;
                if (pass == 0) n_ns += by_ns, n_size += by_size, n_active += by_size && act;
                take = pass == 1 && ((want == 0 && by_ns) || (want == 1 && by_size) || (want == 2 && by_size && act));
                if (take) {
                    qwin.w = w, qwin.h = h, qwin.active = act, qwin.ns = g_strdup(f[4]);
                    qwin.items = g_array_new(FALSE, FALSE, sizeof(struct qitem));
                }
            } else if (take && nf == 7 && !strcmp(f[0], "text") && qwin.items->len < BUDGET) {
                struct qitem it = {{atoi(f[1]), atoi(f[2]), atoi(f[3]), atoi(f[4])}, atoi(f[5]), g_strdup(f[6])};
                g_array_append_val(qwin.items, it);
            }
            g_strfreev(f);
        }
    }
    g_strfreev(ls);
    if (qwin.items) rc = QT_OK;
    else if (n_ns > 1 || n_size > 1) {
        qt_why = g_strdup_printf("its text is not read either: %d of its windows are the layer's", MAX(n_ns, n_size));
        rc = QT_TIED;
    } else {
        qt_why = g_strdup_printf("its text is not read either: none of its windows is the layer (%s, %dx%d)",
                                 layer_ns ? layer_ns : "", win_w, win_h);
        rc = QT_NOWIN;
    }
    return rc;
}

// B's middle inside A.
static int middle_in(const int a[4], const int b[4]) {
    int x = b[0] + b[2] / 2, y = b[1] + b[3] / 2;
    return x >= a[0] && x < a[0] + a[2] && y >= a[1] && y < a[1] + a[3];
}

// Whether item I is a copy of one before it drawn over the other: the same words, each one's middle in
// the other (a shadow or an outline made of a second Text).
static int qtext_copy(guint i) {
    struct qitem *it = &g_array_index(qwin.items, struct qitem, i);
    for (guint k = 0; k < i; k++) {
        struct qitem *o = &g_array_index(qwin.items, struct qitem, k);
        if (!strcmp(o->text, it->text) && middle_in(o->b, it->b) && middle_in(it->b, o->b)) return 1;
    }
    return 0;
}

// The layer's text items, one level under its frame: as emit prints a node, or as --click weighs one.
static void qtext_emit(void) {
    GPtrArray *none = g_ptr_array_new(), *cut = g_ptr_array_new();
    g_ptr_array_add(cut, "cut"); // (a state of its own: only part of the text shows)
    int whole[4] = {0, 0, qwin.w, qwin.h};
    for (guint i = 0; i < qwin.items->len; i++) {
        struct qitem *it = &g_array_index(qwin.items, struct qitem, i);
        char *s = clean(it->text, full), *key = g_utf8_casefold(s, -1);
        if (*s && !g_hash_table_contains(said, key) && !qtext_copy(i)) {
            GPtrArray *st = it->cut ? cut : none;
            if (click) {
                int vis[4], in_view = meet(it->b, whole, vis);
                hit("text", s, "", NULL, st, it->b, in_view ? vis : NULL, 0);
            } else {
                emit(1, "text", s, "", NULL, st, it->b, NULL);
            }
        }
        g_free(key);
        g_free(s);
    }
    g_ptr_array_free(none, TRUE);
    g_ptr_array_free(cut, TRUE);
}

// The layer with nothing from AT-SPI: its window's frame, named by its namespace, and its text.
static void qtext_only(void) {
    GPtrArray *none = g_ptr_array_new();
    int b[4] = {0, 0, qwin.w, qwin.h};
    const char *ns = qwin.ns ? qwin.ns : "";
    if (!click) emit(0, "frame", ns, "", NULL, none, b, NULL);
    path[0] = g_strdup_printf("frame \"%s\"", ns);
    path_full[0] = g_strdup(path[0]);
    path_n = 1;
    qtext_emit();
    path_n = 0;
    g_ptr_array_free(none, TRUE);
}

// --layer: the frame of APPS that is the layer's size (win_w x win_h) into *win, else says why and
// returns the exit code. Its frame with nothing under it is said apart: that is a layer whose items
// set no Accessible role, not a build that publishes no tree (Quickshell before 0.3.2: no frame).
static int layer_frame(GPtrArray *apps, long pid, AtspiAccessible **win) {
    GPtrArray *same = g_ptr_array_new_with_free_func(g_object_unref);
    GString *sizes = g_string_new(NULL);
    for (guint i = 0; i < apps->len; i++) {
        AtspiAccessible *app = apps->pdata[i];
        gint n = child_count(app);
        for (int j = 0; j < MIN(n, 200); j++) {
            AtspiAccessible *f = child_at(app, j);
            if (!f) continue;
            int w, h;
            if (frame_size(f, &w, &h)) {
                g_string_append_printf(sizes, "%s%dx%d", sizes->len ? ", " : "", w, h);
                if (w == win_w && h == win_h) { g_ptr_array_add(same, f); f = NULL; }
            }
            if (f) g_object_unref(f);
        }
    }
    if (same->len > 1 && active_hint >= 0) {
        int act = 0, at = -1;
        for (guint i = 0; i < same->len; i++)
            if (is_active(same->pdata[i])) act++, at = (int)i;
        if (act == 1) {
            if (active_hint) {
                AtspiAccessible *f = g_object_ref(same->pdata[at]);
                g_ptr_array_set_size(same, 0);
                g_ptr_array_add(same, f);
            } else {
                g_ptr_array_remove_index(same, at);
            }
        }
    }
    // Several of that size, none with anything under it: which is the layer's does not matter, it
    // publishes nothing either way (Omarchy 4.5.0-rc2's bar is full-screen too, beside the wallpaper;
    // #315 is the case of one that has items).
    int empty = 0;
    for (guint i = 0; i < same->len; i++)
        if (child_count(same->pdata[i]) <= 0) empty++;
    int rc = 0;
    if (same->len == 0) {
        g_string_append_printf(frame_why, "no accessibility tree for the layer: none of its application's (pid %ld) windows is %dx%d (they are %s)\n",
                pid, win_w, win_h, sizes->len ? sizes->str : "none");
        rc = 3;
    } else if (same->len > 1 && empty == (int)same->len) {
        g_string_append_printf(frame_why, "the layer publishes no accessible items (nothing in it sets an Accessible role)\n");
        rc = 5;
    } else if (same->len > 1) {
        g_string_append_printf(frame_why, "%u of its application's (pid %ld) windows are %dx%d, and they have no names: which one is the layer's cannot be told\n",
                same->len, pid, win_w, win_h);
        rc = 6;
    } else if (child_count(same->pdata[0]) <= 0) {
        g_string_append_printf(frame_why, "the layer publishes no accessible items (nothing in it sets an Accessible role)\n");
        rc = 5;
    } else {
        *win = g_object_ref(same->pdata[0]);
    }
    g_ptr_array_unref(same);
    g_string_free(sizes, TRUE);
    return rc;
}

// Why a node --click found cannot be clicked where it is.
static const char *out_of_view(const struct hit *h) {
    if (h->hidden) return "hidden (it, or what it is in, is not showing)";
    if (!h->hasb) return "it has no bounds";
    return "not in view (outside its window or what it is in: scroll it into view first)";
}

// --click: the node to click, as the header says; its exit code.
static int pick(void) {
    int exact = 0, other = 0;
    for (guint i = 0; i < hits->len; i++) exact |= ((struct hit *)hits->pdata[i])->exact;
    GPtrArray *m = g_ptr_array_new(), *v = g_ptr_array_new();
    for (guint i = 0; i < hits->len; i++) {
        struct hit *h = hits->pdata[i];
        if (h->exact || !exact) g_ptr_array_add(m, h), other |= !h->label;
    }
    for (guint i = 0; i < m->len; i++) {
        struct hit *h = m->pdata[i];
        if (other && h->label) continue;
        if (!h->hidden && h->hasvis) g_ptr_array_add(v, h);
    }
    const char *in_what = opt_layer ? "layer" : "window";
    int rc = 0;
    struct hit *t = NULL;
    if (m->len == 0) {
        fprintf(stderr, "nothing in the %s is named \"%s\"%s\n", in_what, click,
                cut_short() ? " (in the nodes read: it stopped at its limit)" : "");
        rc = 1;
    } else if (click_index > 0 && (guint)click_index > v->len) {
        fprintf(stderr, "--index %d: %u in view %s named \"%s\"\n", click_index, v->len, v->len == 1 ? "is" : "are", click);
        for (guint i = 0; i < v->len; i++) fprintf(stderr, "  %u: %s\n", i + 1, ((struct hit *)v->pdata[i])->line);
        rc = 8;
    } else if (click_index > 0) {
        t = v->pdata[click_index - 1];
    } else if (v->len == 1) {
        t = v->pdata[0];
    } else if (v->len > 1) {
        fprintf(stderr, "%u in view are named \"%s\": pick one with --index N\n", v->len, click);
        for (guint i = 0; i < v->len; i++) fprintf(stderr, "  %u: %s\n", i + 1, ((struct hit *)v->pdata[i])->line);
        rc = 8;
    } else {
        fprintf(stderr, "nothing named \"%s\" is in view:\n", click);
        for (guint i = 0; i < MIN(m->len, 8); i++) {
            struct hit *h = m->pdata[i];
            fprintf(stderr, "  %s: %s\n", h->line, out_of_view(h));
        }
        if (m->len > 8) fprintf(stderr, "  and %u more\n", m->len - 8);
        rc = 9;
    }
    // (#543: the target behind a dialog drawn over it, not in it: a click lands on the dialog)
    const char *over = NULL;
    if (t && !t->in_dlg) {
        int cx = t->vis[0] + t->vis[2] / 2, cy = t->vis[1] + t->vis[3] / 2;
        for (int i = 0; i < ndlg && !over; i++)
            if (cx >= dlg_b[i][0] && cy >= dlg_b[i][1] && cx < dlg_b[i][0] + dlg_b[i][2] && cy < dlg_b[i][1] + dlg_b[i][3])
                over = dlg_line[i];
    }
    if (t && t->disabled) {
        fprintf(stderr, "%s: disabled\n", t->line);
        rc = 9;
    } else if (over) {
        fprintf(stderr, "%s: behind %s, which is open over it: a click there lands on the %s; answer it first\n",
                t->line, over, strncmp(over, "alert", 5) ? "dialog" : "alert");
        rc = 9;
    } else if (t) {
        printf("%d %d\n%s\n", t->vis[0] + t->vis[2] / 2 + layer_ox, t->vis[1] + t->vis[3] / 2 + layer_oy, t->line);
    }
    g_ptr_array_free(m, TRUE);
    g_ptr_array_free(v, TRUE);
    return rc;
}

// ---- --act (#597 step 3, NOTES finding 929): one thing done to the control the walk found ----

static GString *ans;       // the answer: one JSON object
static char *fill_text;    // fill's text, from stdin (never argv; never printed)
#define SETTLE_MS 500      // a read-back's wait for the app to settle (GTK 4 applies a set later)

static void ans_key(const char *k) { g_string_append_printf(ans, ", \"%s\": ", k); }
static void ans_s(const char *k, const char *v) {
    ans_key(k);
    if (v) json_str(ans, v);
    else g_string_append(ans, "null");
}
static void ans_i(const char *k, long v) { ans_key(k), g_string_append_printf(ans, "%ld", v); }
static void ans_b(const char *k, int v) { ans_key(k), g_string_append(ans, v ? "true" : "false"); }
// Bounds (window coordinates as tree prints them, a layer's offset in), flat or under K.
static void ans_box(const char *k, const int b[4]) {
    if (k) ans_key(k), g_string_append_c(ans, '{');
    else g_string_append(ans, ", ");
    box_json(ans, b);
    if (k) g_string_append_c(ans, '}');
}
// The control's bounds, and the part of them a pointer reaches (null: out of view).
static void ans_target(void) {
    if (tgt.hasb) ans_box(NULL, tgt.b);
    if (tgt.hasvis) ans_box("visible", tgt.vis);
    else ans_s("visible", NULL);
}
// The answer printed, with EXIT; a failure's words (WHY) also on stderr, as one line.
static int answer(int rc, const char *why) {
    if (why) {
        ans_s("why", why);
        fprintf(stderr, "omabox-tree: act: %s\n", why);
    }
    g_string_append(ans, "}\n");
    fputs(ans->str, stdout);
    return rc;
}

// ms of waiting, the box's bus served meanwhile.
static void pause_ms(int ms) {
    for (double end = now() + ms / 1000.0; now() < end;)
        if (!g_main_context_iteration(NULL, FALSE)) g_usleep(10000);
}
// Whether X has state ST now (libatspi's cached states dropped first).
static int state_now(AtspiAccessible *x, AtspiStateType st) {
    atspi_accessible_clear_cache_single(x);
    AtspiStateSet *ss = atspi_accessible_get_state_set(x);
    int r = ss && atspi_state_set_contains(ss, st);
    if (ss) g_object_unref(ss);
    return r;
}
// Polls (every 50 ms, SETTLE_MS at most) until X has ST; whether it has.
static int wait_state(AtspiAccessible *x, AtspiStateType st) {
    for (double end = now() + SETTLE_MS / 1000.0;; pause_ms(50))
        if (state_now(x, st) || now() > end) return state_now(x, st);
}
// X's bounds now, as the walk said the target's (its popup offset and page scale).
static int bounds_now(AtspiAccessible *x, int b[4]) {
    atspi_accessible_clear_cache_single(x);
    if (!extents_in(x, ATSPI_COORD_TYPE_WINDOW, b)) return 0;
    b[0] += tgt.offx, b[1] += tgt.offy;
    if (tgt.scale) unscale(b, tgt.scale);
    return b[2] > 0 && b[3] > 0;
}

// X's action names (16 at most) into NAMES, their count. Its Action interface only when advertised.
static int action_names(AtspiAccessible *x, char *names[16]) {
    memset(names, 0, 16 * sizeof *names);
    AtspiAction *ac = atspi_accessible_get_action_iface(x);
    if (!ac) return 0;
    GError *e = NULL;
    gint n = atspi_action_get_n_actions(ac, &e);
    no_answer(e);
    g_clear_error(&e);
    n = MIN(MAX(n, 0), 16);
    for (gint i = 0; i < n; i++) names[i] = atspi_action_get_action_name(ac, i, NULL);
    g_object_unref(ac);
    return n;
}
static void names_free(char *names[16]) {
    for (int i = 0; i < 16; i++) g_free(names[i]);
}

enum { DONE = 0, FAILED = -1, NO_ANSWER = -2 };
// Does X's action I (NAME); "action NAME" into *did. DONE, FAILED (*why), NO_ANSWER (rule 5: sent, not
// answered: a handler may be blocking in a dialog).
static int do_action(AtspiAccessible *x, int i, const char *name, char **did, char **why) {
    AtspiAction *ac = atspi_accessible_get_action_iface(x);
    *did = g_strdup_printf("action %s", name);
    if (!ac) {
        *why = g_strdup("its Action interface is gone");
        return FAILED;
    }
    GError *e = NULL;
    gboolean ok = atspi_action_do_action(ac, i, &e);
    g_object_unref(ac);
    int rc = DONE;
    if (e && no_answer(e)) rc = NO_ANSWER;
    else if (e) *why = g_strdup_printf("the action %s failed: %s", name, e->message), rc = FAILED;
    else if (!ok) *why = g_strdup_printf("the action %s returned false", name), rc = FAILED;
    g_clear_error(&e);
    return rc;
}
// Does X's first action among WANT (controls.h's lists); 1 none such, else do_action's.
static int do_named(AtspiAccessible *x, const char *const *want, char **did, char **why) {
    char *names[16];
    int n = action_names(x, names), i = ctl_pick_named((const char *const *)names, n, want), rc = 1;
    if (i >= 0) rc = do_action(x, i, names[i], did, why);
    names_free(names);
    return rc;
}

// A field's text now, raw (a password field's never: NULL, its length in *count).
static char *field_text(AtspiAccessible *x, int *count) {
    atspi_accessible_clear_cache_single(x);
    AtspiText *t = atspi_accessible_get_text_iface(x);
    *count = -1;
    if (!t) return NULL;
    GError *e = NULL;
    *count = atspi_text_get_character_count(t, &e);
    g_clear_error(&e);
    char *s = NULL;
    if (!secret_role(tgt.role)) s = *count > 0 ? atspi_text_get_text(t, 0, MIN(*count, 1 << 20), NULL) : NULL;
    if (!s && !secret_role(tgt.role)) s = g_strdup("");
    g_object_unref(t);
    return s;
}
// A combo box's shown choice now, as --controls reads it.
static char *choice_now(AtspiAccessible *x) {
    atspi_accessible_clear_cache(x);
    char *v = value_of(x);
    if (!v) v = combo_choice(x);
    if (!v) v = combo_shown(x, 0);
    // (GTK 4's DropDown says its choice as its own name, measured in step 3, and nothing else does)
    if (!v) {
        v = name_of(x, full);
        if (!*v) g_clear_pointer(&v, g_free);
    }
    return v;
}

// A combo box's options: the items under it (menu, list and the like in between), each named by its
// name, else its first texts (GTK 4's rows are nameless). Bounded (5 levels, OPTIONS_MAX nodes, the
// deadline); one that stopped short, or lost a call, says so in options_cut: what it lacks is not known
// to be no option (#610).
static int options_cut;
static void options_scan(AtspiAccessible *x, int depth, GPtrArray *opts, GPtrArray *names, int *left) {
    int lost = noreply;
    noreply = 0;
    gint n = child_count(x);
    for (int i = 0; i < n; i++) {
        if (*left <= 0 || (deadline_at && now() > deadline_at)) {
            options_cut = 1;
            break;
        }
        AtspiAccessible *c = child_at(x, i);
        if (!c) continue;
        (*left)--;
        char *r = role_of(c);
        if (secret_role(r)) {
        } else if (ctl_in_set(r, OPTION_ROLES)) {
            char *nm = name_of(c, full);
            if (!*nm) {
                GString *g = g_string_new(NULL);
                int l = 40, found = 0;
                texts_scan(c, 0, g, &l, &found);
                g_free(nm);
                nm = g_string_free(g, FALSE);
            }
            g_ptr_array_add(opts, g_object_ref(c));
            g_ptr_array_add(names, nm);
        } else if (depth < 5) {
            options_scan(c, depth + 1, opts, names, left);
        }
        g_free(r);
        g_object_unref(c);
    }
    if (noreply) options_cut = 1;
    noreply |= lost;
}
static void ans_names(const char *k, GPtrArray *names) {
    ans_key(k), g_string_append_c(ans, '[');
    for (guint i = 0; i < names->len; i++) {
        if (i) g_string_append(ans, ", ");
        json_str(ans, names->pdata[i]);
    }
    g_string_append_c(ans, ']');
}
// Rule 7's read-back: polls the combo's shown choice until it is WANT (SETTLE_MS at most); what it shows.
static char *wait_choice(const char *want) {
    char *v = NULL;
    for (double end = now() + SETTLE_MS / 1000.0;; pause_ms(50)) {
        g_free(v);
        v = choice_now(tgt.a);
        if ((v && !strcmp(v, want)) || now() > end) return v;
    }
}

static int act_press(void);
static int act_select(void) {
    if (!ctl_is_row(tgt.role)) return answer(1, "not a row (a list item, tree item or table cell): press it instead");
    GString *did = g_string_new(NULL);
    int sel = 0, tried = 0;
    char *why = NULL;
    // The parent's Selection, by the row's place in it (rule 3).
    AtspiSelection *s = tgt.parent ? atspi_accessible_get_selection_iface(tgt.parent) : NULL;
    if (s) {
        GError *e = NULL;
        gint idx = atspi_accessible_get_index_in_parent(tgt.a, &e);
        if (!e && idx >= 0) {
            gboolean ok = atspi_selection_select_child(s, idx, &e);
            g_string_append(did, "select");
            tried = 1;
            if (!e && ok) sel = wait_state(tgt.a, ATSPI_STATE_SELECTED);
        }
        g_clear_error(&e);
        g_object_unref(s);
    }
    // Else its own toggle or select; never activate or open (a double-click).
    if (!sel) {
        char *d = NULL;
        int rc = do_named(tgt.a, ROW_ACTIONS, &d, &why);
        if (rc != 1) {
            g_string_append_printf(did, "%s%s", did->len ? ", then " : "", d);
            tried = 1;
            if (rc == DONE || rc == NO_ANSWER) sel = wait_state(tgt.a, ATSPI_STATE_SELECTED);
        }
        g_free(d);
    }
    ans_s("did", tried ? did->str : "nothing");
    g_string_free(did, TRUE);
    if (!tried) {
        g_free(why);
        ans_s("need", "pointer");
        ans_target();
        return answer(0, "the row's list has no Selection and the row no toggle or select action: click it");
    }
    ans_b("selected", sel);
    int rc = answer(sel ? 0 : 1, sel ? NULL : why ? why : "the row does not say it is selected after it");
    g_free(why);
    return rc;
}

static int act_press(void) {
    if (tgt.how == HOW_SELECT) return act_select();
    if (tgt.how == HOW_POINTER) {
        ans_s("did", "nothing");
        ans_s("need", "pointer");
        ans_target();
        return answer(0, "it publishes no action a press takes: click it");
    }
    char *did = NULL, *why = NULL;
    int rc = do_action(tgt.a, tgt.act_i, tgt.action, &did, &why);
    ans_s("did", did);
    ans_b("answered", rc != NO_ANSWER);
    ans_target();
    int r = answer(rc == FAILED ? 1 : 0, why);
    g_free(did);
    g_free(why);
    return r;
}

static int act_fill(void) {
    int editable_combo = !strcmp(tgt.role, "combo box") && state_now(tgt.a, ATSPI_STATE_EDITABLE);
    if (!ctl_is_field(tgt.role) && !editable_combo) return answer(1, "not a text field");
    int secret_field = secret_role(tgt.role);
    long want_len = g_utf8_strlen(fill_text, -1);
    AtspiEditableText *ed = atspi_accessible_get_editable_text_iface(tgt.a);
    if (!ed) {
        ans_s("did", "nothing");
        ans_s("need", "keys");
        ans_b("multi_line", state_now(tgt.a, ATSPI_STATE_MULTI_LINE));
        ans_target();
        return answer(0, "the field has no EditableText interface: focus it and type");
    }
    GError *e = NULL;
    gboolean ok = atspi_editable_text_set_text_contents(ed, fill_text, &e);
    g_object_unref(ed);
    ans_s("did", "set text");
    if (e || !ok) {
        int late_answer = e && no_answer(e);
        char *why = late_answer ? g_strdup("the app did not answer the set in time (it may still apply): read it back with --act read")
                    : e ? g_strdup_printf("the set was refused (%s): focus it and type", e->message)
                        : g_strdup("the set was refused (it returned false): focus it and type");
        g_clear_error(&e);
        if (!late_answer) ans_s("need", "keys"), ans_b("multi_line", state_now(tgt.a, ATSPI_STATE_MULTI_LINE));
        ans_target();
        int r = answer(late_answer ? 1 : 0, why);
        g_free(why);
        return r;
    }
    // Read back until it has said the same for 150 ms (a rewrite lands after the set), SETTLE_MS at most.
    char *got = NULL, *last = NULL;
    int count = -1, last_count = -2;
    double end = now() + SETTLE_MS / 1000.0, same_since = 0;
    for (;; pause_ms(50)) {
        g_free(got);
        got = field_text(tgt.a, &count);
        int same = count == last_count && (secret_field || (got && last && !strcmp(got, last)));
        if (!same) same_since = now();
        int equal = secret_field ? count == want_len : got && !strcmp(got, fill_text);
        if ((equal && now() - same_since >= 0.15) || now() > end) break;
        g_free(last);
        last = g_strdup(got);
        last_count = count;
    }
    g_free(last);
    int equal = secret_field ? count == want_len : got && !strcmp(got, fill_text);
    if (count < 0) {
        g_free(got);
        ans_b("checked", 0);
        return answer(0, "set, but the field has no Text interface to read it back by");
    }
    if (secret_field) {
        // (#586: its text is never read; the count is what it has, as tree says it)
        ans_i("length", want_len);
        ans_i("reads_length", count);
    } else {
        ans_s("reads", got);
    }
    g_free(got);
    ans_b("equal", equal);
    return answer(equal ? 0 : 1, equal ? NULL : secret_field ? "the field holds another number of characters than were set"
                                                            : "the field reads otherwise than was set (the app rewrote it?)");
}

static int act_read(void) {
    ans_s("did", "read");
    int count = -1;
    if (ctl_is_field(tgt.role) || (!strcmp(tgt.role, "combo box") && state_now(tgt.a, ATSPI_STATE_EDITABLE))) {
        char *s = field_text(tgt.a, &count);
        if (secret_role(tgt.role)) ans_i("length", count);
        else ans_s("reads", s);
        g_free(s);
    } else if (!strcmp(tgt.role, "combo box")) {
        char *v = choice_now(tgt.a);
        ans_s("reads", v);
        g_free(v);
    } else {
        ans_s("reads", tgt.value);
    }
    const AtspiStateType st[] = {ATSPI_STATE_FOCUSED, ATSPI_STATE_CHECKED, ATSPI_STATE_SELECTED, ATSPI_STATE_EXPANDED};
    const char *w[] = {"focused", "checked", "selected", "expanded"};
    ans_key("states"), g_string_append_c(ans, '[');
    atspi_accessible_clear_cache_single(tgt.a);
    AtspiStateSet *ss = atspi_accessible_get_state_set(tgt.a);
    for (int i = 0, k = 0; ss && i < 4; i++)
        if (atspi_state_set_contains(ss, st[i])) g_string_append_printf(ans, "%s\"%s\"", k++ ? ", " : "", w[i]);
    if (ss) g_object_unref(ss);
    g_string_append_c(ans, ']');
    return answer(0, NULL);
}

// choose-selection and choose-option (rule 7): the option named --option, by the combo's own
// Selection or by the option's own select or click action, read back from the combo's shown choice.
static int act_choose(int by_selection) {
    if (strcmp(tgt.role, "combo box")) return answer(1, "not a combo box");
    GPtrArray *opts = g_ptr_array_new_with_free_func(g_object_unref), *names = g_ptr_array_new_with_free_func(g_free);
    int left = OPTIONS_MAX;
    options_scan(tgt.a, 0, opts, names, &left);
    int i = ctl_option_pick((const char *const *)names->pdata, (int)names->len, act_option, act_index);
    char *did = NULL, *why = NULL;
    if (i < 0) {
        why = g_strdup_printf("no option named \"%s\" among the %u it publishes%s", act_option, names->len,
                              names->len ? "" : " (none while closed: open it with --act open)");
    } else if (by_selection) {
        AtspiSelection *s = atspi_accessible_get_selection_iface(tgt.a);
        if (!s) why = g_strdup("the combo box has no Selection of its own");
        else {
            GError *e = NULL;
            gboolean ok = atspi_selection_select_child(s, i, &e);
            did = g_strdup_printf("select %d", i);
            if (e) why = g_strdup_printf("its Selection failed: %s", e->message);
            else if (!ok) why = g_strdup("its Selection returned false");
            g_clear_error(&e);
            g_object_unref(s);
        }
    } else {
        int rc = do_named(opts->pdata[i], OPTION_ACTIONS, &did, &why);
        if (rc == 1) why = g_strdup_printf("the option \"%s\" has no select or click action", (char *)names->pdata[i]);
    }
    char *reads = i >= 0 && did && !why ? wait_choice(names->pdata[i]) : choice_now(tgt.a);
    int chose = i >= 0 && reads && !strcmp(reads, names->pdata[i]);
    if (!why && !chose) why = g_strdup("the combo box does not show the option after it");
    ans_s("did", did ? did : "nothing");
    ans_b("chose", chose);
    ans_s("reads", reads);
    ans_names("options", names);
    ans_b("cut", options_cut);
    int r = answer(chose ? 0 : 1, chose ? NULL : why);
    g_free(reads);
    g_free(did);
    g_free(why);
    g_ptr_array_unref(opts);
    g_ptr_array_unref(names);
    return r;
}

// The combo's toggle-button child (GTK 4's DropDown), within two levels, or NULL.
static AtspiAccessible *toggle_child(AtspiAccessible *x, int depth) {
    AtspiAccessible *found = NULL;
    gint n = child_count(x);
    for (int i = 0; i < MIN(n, 8) && !found; i++) {
        AtspiAccessible *c = child_at(x, i);
        if (!c) continue;
        char *r = role_of(c);
        if (!strcmp(r, "toggle button") || !strcmp(r, "button") || !strcmp(r, "push button")) found = g_object_ref(c);
        else if (depth < 1 && strcmp(r, "menu") && strcmp(r, "list")) found = toggle_child(c, depth + 1);
        g_free(r);
        g_object_unref(c);
    }
    return found;
}
// Whether X shows (SHOWING and VISIBLE).
static int showing_now(AtspiAccessible *x) {
    return state_now(x, ATSPI_STATE_SHOWING) && state_now(x, ATSPI_STATE_VISIBLE);
}

// The part of option O its list shows: a long list's first and last row are cut by its edges (#610).
static int option_place(AtspiAccessible *o, int b[4]) {
    if (!bounds_now(o, b)) return 0;
    AtspiAccessible *list = atspi_accessible_get_parent(o, NULL);
    int lb[4], r = !list || !bounds_now(list, lb) || meet(b, lb, b);
    if (list) g_object_unref(list);
    return r;
}

// open: the combo opened for the CLI's pointer, and the options that show, each with its place (`options`
// and `places`, one for one); --option waits for that one among them. place (OPENS 0): the same of what
// is open now, nothing done: a list's first place is not always its last (#617), so the CLI asks again.
static int act_open(int opens) {
    if (strcmp(tgt.role, "combo box")) return answer(1, "not a combo box");
    char *did = NULL, *why = NULL;
    int rc = opens ? do_named(tgt.a, OPEN_ACTIONS, &did, &why) : DONE;
    AtspiAccessible *tb = opens ? NULL : toggle_child(tgt.a, 0);
    if (rc == 1 && (tb = toggle_child(tgt.a, 0))) {
        rc = do_named(tb, OPEN_ACTIONS, &did, &why);
        if (rc != 1) {
            char *d = g_strdup_printf("its toggle button's %s", did);
            g_free(did);
            did = d;
        }
    }
    // No action opens it, but it is open already (the CLI's pointer opened it, #597 step 5): what it
    // shows is read as after an open of its own; else the CLI clicks it.
    int already = 0;
    if (rc == 1) {
        already = state_now(tgt.a, ATSPI_STATE_EXPANDED) || (tb && state_now(tb, ATSPI_STATE_EXPANDED));
        if (!already) {
            GPtrArray *opts = g_ptr_array_new_with_free_func(g_object_unref), *all = g_ptr_array_new_with_free_func(g_free);
            int left = OPTIONS_MAX;
            atspi_accessible_clear_cache(tgt.a);
            options_scan(tgt.a, 0, opts, all, &left);
            for (guint i = 0; i < opts->len && !already; i++) already = showing_now(opts->pdata[i]);
            g_ptr_array_unref(opts);
            g_ptr_array_unref(all);
        }
    }
    if (rc == 1 && !already) {
        if (tb) g_object_unref(tb);
        ans_s("did", "nothing");
        ans_s("need", "pointer");
        ans_target();
        return answer(0, "it has no action that opens it: click it");
    }
    ans_s("did", already ? "nothing (open already)" : opens ? did : "nothing");
    if (rc == FAILED) {
        if (tb) g_object_unref(tb);
        int r = answer(1, why);
        g_free(did), g_free(why);
        return r;
    }
    // Wait (SETTLE_MS) for it to say EXPANDED or for options to show, the one asked for among them.
    int expanded = 0, shown = 0, have = 0;
    GPtrArray *names = NULL;
    GString *places = g_string_new(NULL);
    for (double end = now() + SETTLE_MS / 1000.0;; pause_ms(50)) {
        expanded = state_now(tgt.a, ATSPI_STATE_EXPANDED) || (tb && state_now(tb, ATSPI_STATE_EXPANDED));
        GPtrArray *opts = g_ptr_array_new_with_free_func(g_object_unref);
        if (names) g_ptr_array_unref(names);
        names = g_ptr_array_new_with_free_func(g_free);
        GPtrArray *all = g_ptr_array_new_with_free_func(g_free);
        int left = OPTIONS_MAX;
        atspi_accessible_clear_cache(tgt.a);
        options_scan(tgt.a, 0, opts, all, &left);
        g_string_truncate(places, 0);
        for (guint i = 0; i < opts->len; i++) {
            int ob[4];
            if (!showing_now(opts->pdata[i]) || !option_place(opts->pdata[i], ob)) continue;
            g_ptr_array_add(names, g_strdup(all->pdata[i]));
            g_string_append(places, places->len ? ", {" : "{"), box_json(places, ob), g_string_append_c(places, '}');
        }
        shown = (int)names->len;
        have = act_option && ctl_option_pick((const char *const *)names->pdata, shown, act_option, act_index) >= 0;
        g_ptr_array_unref(opts);
        g_ptr_array_unref(all);
        if ((act_option ? have : shown || (opens && expanded)) || now() > end) break;
    }
    if (tb) g_object_unref(tb);
    ans_b("answered", rc != NO_ANSWER);
    ans_b("expanded", expanded);
    ans_i("showing", shown);
    ans_names("options", names);
    ans_key("places"), g_string_append_printf(ans, "[%s]", places->str);
    ans_b("cut", options_cut);
    ans_target();
    g_ptr_array_unref(names);
    g_string_free(places, TRUE);
    g_free(did);
    g_free(why);
    return answer(0, NULL);
}

// focus (rule 8): grab_focus, else a Set Focus action, read back from FOCUSED; never the field's activate.
static int act_focus(void) {
    GString *did = g_string_new("grab_focus");
    int ok = 0;
    AtspiComponent *c = atspi_accessible_get_component_iface(tgt.a);
    if (c) {
        GError *e = NULL;
        ok = atspi_component_grab_focus(c, &e) && !e;
        g_clear_error(&e);
        g_object_unref(c);
    }
    if (!ok) {
        char *d = NULL, *why = NULL;
        if (do_named(tgt.a, FOCUS_ACTIONS, &d, &why) != 1) g_string_append_printf(did, " (failed), then %s", d);
        else g_string_append(did, " (failed)");
        g_free(d), g_free(why);
    }
    int focused = wait_state(tgt.a, ATSPI_STATE_FOCUSED);
    ans_s("did", did->str);
    g_string_free(did, TRUE);
    ans_b("focused", focused);
    if (!focused) ans_s("need", "pointer");
    ans_target();
    return answer(0, focused ? NULL : "it does not say it is focused after it: click it");
}

// scroll (rule 9): scroll_to, checked by the control's place before and after.
static int act_scroll(void) {
    ans_s("did", "scroll_to");
    if (tgt.hasb) ans_box("before", tgt.b);
    AtspiComponent *c = atspi_accessible_get_component_iface(tgt.a);
    if (!c) return answer(1, "it has no Component interface to scroll by: use omabox scroll");
    GError *e = NULL;
    gboolean ok = atspi_component_scroll_to(c, ATSPI_SCROLL_ANYWHERE, &e);
    g_object_unref(c);
    // (GTK 4 and Qt fail it with an empty message: no empty parentheses then)
    char *why = e && e->message && *e->message ? g_strdup_printf("the toolkit's scroll_to failed (%s): use omabox scroll", e->message)
                : e ? g_strdup("the toolkit's scroll_to failed: use omabox scroll")
                : !ok ? g_strdup("the toolkit's scroll_to returned false: use omabox scroll") : NULL;
    g_clear_error(&e);
    if (why) {
        int r = answer(1, why);
        g_free(why);
        return r;
    }
    int b[4], hasb = 0, moved = 0;
    for (double end = now() + SETTLE_MS / 1000.0;; pause_ms(50)) {
        hasb = bounds_now(tgt.a, b);
        moved = hasb && tgt.hasb && memcmp(b, tgt.b, sizeof b);
        if (moved || tgt.in_view || now() > end) break;
    }
    if (hasb) ans_box("after", b);
    int whole[4] = {0, 0, win_w, win_h}, o[4];
    int in_view = hasb && (win_w <= 0 || meet(b, whole, o));
    ans_b("moved", moved);
    ans_b("in_view", in_view);
    if (!moved && !tgt.in_view) return answer(1, "scroll_to said yes and it did not move: use omabox scroll");
    return answer(0, NULL);
}

// The control asked for, checked (rule 10's last line of defence: the CLI checks first), then the
// verb. Exit 3 when it is gone, or its role or name is not the one asked for.
static int act_run(void) {
    ans = g_string_new(NULL);
    g_string_append_printf(ans, "{\"verb\": \"%s\"", VERB_WORD[act_verb]);
    const char *stale = NULL;
    if (!tgt.found) stale = cut_short() ? "not reached" : "gone";
    else if (strcmp(tgt.role, act_role)) stale = "role";
    // (a field the app made read-only, a code's once it is full, still reads and takes the focus)
    else if (tgt.found == 2 && !(ctl_is_field(tgt.role) && (act_verb == VERB_READ || act_verb == VERB_FOCUS))) stale = "control";
    else if (strcmp(tgt.name, act_name)) stale = "name";
    if (stale) {
        ans_s("stale", stale);
        if (tgt.found) ans_s("role", tgt.role);
        if (tgt.found) ans_s("name", tgt.name);
        char *why = !strcmp(stale, "gone")
                        ? g_strdup_printf("stale: gone (no control at %s %s in the window's listing)", act_bus, act_path)
                    : !strcmp(stale, "not reached") ? g_strdup("stale: not reached (the read of the window was cut short)")
                    : !strcmp(stale, "control") ? g_strdup(ctl_is_field(tgt.role) ? "stale: no longer editable" : "stale: no longer a control")
                    : !strcmp(stale, "role") ? g_strdup_printf("stale: role (it is a %s now, not a %s)", tgt.role, act_role)
                                             : g_strdup_printf("stale: name (it is \"%s\" now, not \"%s\")", tgt.name, act_name);
        int r = answer(3, why);
        g_free(why);
        return r;
    }
    ans_s("role", tgt.role);
    ans_s("name", tgt.name);
    // Rule 4: disabled, checked before anything (the call's return says nothing); a slider and a spin
    // button refused. A read is no change: it reads either.
    if (act_verb != VERB_READ && act_verb != VERB_SCROLL) {
        if (tgt.how == HOW_DISABLED) return answer(1, "disabled: refused");
        if (tgt.how == HOW_REFUSED) return answer(1, "a slider or spin button: refused (its value is set by keys or the pointer)");
    }
    switch (act_verb) {
    case VERB_PRESS: return act_press();
    case VERB_SELECT: return act_select();
    case VERB_FILL: return act_fill();
    case VERB_READ: return act_read();
    case VERB_CHOOSE_SELECTION: return act_choose(1);
    case VERB_CHOOSE_OPTION: return act_choose(0);
    case VERB_OPEN: return act_open(1);
    case VERB_PLACE: return act_open(0);
    case VERB_FOCUS: return act_focus();
    case VERB_SCROLL: return act_scroll();
    default: return answer(2, "no such verb");
    }
}

static int tree_main(int argc, char **argv);
static int found_or_not(void);
static void walk_cut_note(void);
static void text_cut_note(void);
static int no_reply_exit(void);
static void walk_popups(GPtrArray *apps, AtspiAccessible *win);

// The layer from its text alone (nothing on AT-SPI for it): its frame and text items, printed, or
// --click's pick.
static int text_only(void) {
    qtext_only();
    if (click) return pick();
    if (opt_json) g_string_append(out, out->len ? "]\n" : "[]\n");
    fputs(out->str, stdout);
    text_cut_note();
    return found_or_not();
}

int main(int argc, char **argv) {
    g_log_set_writer_func(glog_writer, NULL, NULL);
    int rc = tree_main(argc, argv);
    if (rc) glog_flush();
    return rc;
}

static int tree_main(int argc, char **argv) {
    if (!omabox_inside_box()) {
        fprintf(stderr, "omabox-tree: only runs inside an omabox box\n");
        return 2;
    }
    long pid = -1;
    const char *title = NULL;
    // (#551) IsEnabled on, before a Chromium started with the flag: one started while it is off never
    // joins the bus, flag or not. Exit 0 when it is on, 4 without a bus.
    if (argc == 2 && !strcmp(argv[1], "--bus-on")) return a11y_bus() < 0 ? 4 : 0;
    for (int i = 1; i < argc; i++) {
        const char *a = argv[i], *v = i + 1 < argc ? argv[i + 1] : NULL;
        if (!strcmp(a, "--all")) opt_all = 1;
        else if (!strcmp(a, "--json")) opt_json = 1;
        else if (!strcmp(a, "--past")) opt_json = opt_past = 1;
        else if (!strcmp(a, "--controls")) opt_controls = 1;
        else if (!strcmp(a, "--texts")) opt_texts = 1;
        else if (!strcmp(a, "--pid") && v) pid = strtol(argv[++i], NULL, 10);
        else if (!strcmp(a, "--title") && v) title = argv[++i];
        else if (!strcmp(a, "--find") && v) find = argv[++i];
        else if (!strcmp(a, "--click") && v) click = argv[++i];
        else if (!strcmp(a, "--index") && v) click_index = atoi(argv[++i]);
        else if (!strcmp(a, "--act") && v) {
            if ((act_verb = ctl_verb_of(argv[++i])) == VERB_NONE) {
                fprintf(stderr, "omabox-tree: --act takes press, select, fill, read, choose-selection, choose-option, open, place, focus or scroll, not %s\n", argv[i]);
                return 2;
            }
        } else if (!strcmp(a, "--bus") && v) act_bus = argv[++i];
        else if (!strcmp(a, "--path") && v) act_path = argv[++i];
        else if (!strcmp(a, "--role") && v) act_role = argv[++i];
        else if (!strcmp(a, "--name") && v) act_name = argv[++i];
        else if (!strcmp(a, "--option") && v) act_option = argv[++i];
        else if (!strcmp(a, "--stdin")) act_stdin = 1;
        else if (!strcmp(a, "--twins") && v) twins = atoi(argv[++i]);
        else if (!strcmp(a, "--peers") && v) peers = argv[++i];
        else if (!strcmp(a, "--address") && v) address = argv[++i];
        else if (!strcmp(a, "--deadline-ms") && v) deadline_ms = atoi(argv[++i]);
        else if (!strcmp(a, "--size") && v) {
            if (sscanf(argv[++i], "%dx%d", &win_w, &win_h) != 2) win_w = win_h = -1;
        } else if (!strcmp(a, "--layer")) opt_layer = 1;
        else if (!strcmp(a, "--namespace") && v) layer_ns = argv[++i];
        else if (!strcmp(a, "--offset") && v) {
            if (sscanf(argv[++i], "%d,%d", &layer_ox, &layer_oy) != 2) layer_ox = layer_oy = 0;
        } else if (!strcmp(a, "--active") && v) {
            v = argv[++i];
            active_hint = !strcmp(v, "yes") ? 1 : !strcmp(v, "no") ? 0 : -1;
        } else {
            fprintf(stderr, "usage: omabox-tree --pid PID [--title TITLE | --layer] [--size WxH] [--twins N] [--peers \"WxH[*]...\"] [--address 0x...] [--offset X,Y] [--namespace NS] [--active yes|no] "
                            "[--find TEXT | --click TEXT [--index N] | --controls [--texts] | --act VERB --bus BUS --path PATH --role ROLE (--name NAME [--option TEXT [--index N]] | --stdin)] "
                            "[--json | --past] [--all] [--deadline-ms N]\n");
            return 2;
        }
    }
    if (act_verb != VERB_NONE) {
        // What the CLI was given to choose or to type comes on stdin, never argv: a command line is seen
        // by every process. With --stdin: the control's name (a GTK 4 drop-down's is its choice), the
        // option (empty: none) and fill's text, a NUL after each of the first two.
        char *in = NULL;
        gsize in_n = 0;
        if (act_stdin || act_verb == VERB_FILL) {
            GString *g = g_string_new(NULL);
            char buf[4096];
            for (ssize_t n; (n = read(0, buf, sizeof buf)) != 0;) {
                if (n < 0 && errno == EINTR) continue;
                if (n < 0 || g->len + n > (gsize)2 << 20) {
                    fprintf(stderr, "omabox-tree: --act: its stdin could not be read, or is over 2 MiB\n");
                    return 2;
                }
                g_string_append_len(g, buf, n);
            }
            in_n = g->len;
            in = g_string_free(g, FALSE);
        }
        if (act_stdin) {
            char *o = memchr(in, 0, in_n), *t = o ? memchr(o + 1, 0, in + in_n - (o + 1)) : NULL;
            if (!t || act_name || act_option) {
                fprintf(stderr, "omabox-tree: --stdin: NAME, NUL, OPTION, NUL, TEXT on stdin, and no --name or --option\n");
                return 2;
            }
            act_name = in;
            if (o[1]) act_option = o + 1;
            in_n -= t + 1 - in;
            in = t + 1;
        }
        if (!act_bus || !act_path || !act_role || !act_name || find || click || opt_all || opt_json || opt_controls) {
            fprintf(stderr, "omabox-tree: --act VERB takes --bus, --path, --role and --name or --stdin (as --controls prints them), "
                            "and no --find, --click, --controls, --json or --all\n");
            return 2;
        }
        if (ctl_verb_option(act_verb) ? !act_option || !*act_option : act_option && act_verb != VERB_OPEN) {
            fprintf(stderr, "omabox-tree: --option TEXT goes with --act choose-selection and choose-option (needed), and open\n");
            return 2;
        }
        if (click_index < 0 || (click_index && !act_option)) {
            fprintf(stderr, "omabox-tree: --index N is 1 or more, with --option\n");
            return 2;
        }
        if (act_verb == VERB_FILL) {
            if (!g_utf8_validate(in, in_n, NULL) || memchr(in, 0, in_n)) {
                fprintf(stderr, "omabox-tree: --act fill: its text (stdin) is not UTF-8 text\n");
                return 2;
            }
            fill_text = in;
        }
        act_index = click_index, click_index = 0;
        opt_controls = 1; // (the same walk, names and rules as the listing the caller read)
    }
    if (opt_layer && win_w <= 0) {
        fprintf(stderr, "omabox-tree: --layer needs the layer's --size WxH\n");
        return 2;
    }
    if (pid <= 0) {
        fprintf(stderr, "omabox-tree: --pid PID is needed\n");
        return 2;
    }
    if (find && !*find) find = NULL;
    if (click && (!*click || find || opt_json || opt_all)) {
        fprintf(stderr, "omabox-tree: --click takes a name, and no --find, --json or --all\n");
        return 2;
    }
    if (opt_controls && (find || click || opt_all)) {
        fprintf(stderr, "omabox-tree: --controls takes no --find, --click or --all (it is JSON already)\n");
        return 2;
    }
    if (opt_texts && (!opt_controls || act_verb != VERB_NONE || opt_layer)) {
        fprintf(stderr, "omabox-tree: --texts goes with --controls, of a window\n");
        return 2;
    }
    if (click_index < 0 || (click_index && !click)) {
        fprintf(stderr, "omabox-tree: --index N is 1 or more, with --click\n");
        return 2;
    }
    g_log_set_handler("dbind", G_LOG_LEVEL_WARNING, dbind_log, NULL);
    g_log_set_handler("atspi", G_LOG_LEVEL_WARNING, dbind_log, NULL);

    out = g_string_new(NULL);
    texts = g_string_new(NULL);
    seen = g_hash_table_new_full(g_str_hash, g_str_equal, g_free, NULL);
    frame_why = g_string_new(NULL);
    if (click) hits = g_ptr_array_new();
    if (find || click || opt_past) full = G_MAXLONG;
    // A layer's text (#467): read first, so a layer with nothing on AT-SPI is still read.
    int qt = QT_NONE;
    // (--controls: a text item is no control; a layer with nothing on AT-SPI lists none)
    if (opt_layer) {
        said = g_hash_table_new_full(g_str_hash, g_str_equal, g_free, NULL);
        if (!opt_controls) qt = qtext_load(pid);
    }

    // libatspi asks no application for a connection of its own: a Qt one warns of that in its own log (#667,
    // finding 968). It asks them all as it first lists them, so before its init. own_line() asks the one read.
    g_setenv("ATSPI_DISABLE_P2P", "1", TRUE);
    int was_off = a11y_bus();
    if (was_off < 0 && qt == QT_OK) return text_only();
    if (was_off < 0) return 4;
    if (atspi_init() < 0) {
        if (qt == QT_OK) return text_only();
        fprintf(stderr, "omabox-tree: could not reach the accessibility bus\n");
        return 4;
    }
    // (a short deadline gets short calls: one the app does not answer costs at most a quarter of it)
    if (deadline_ms > 0) {
        deadline_at = now() + deadline_ms / 1000.0;
        call_ms = MAX(100, MIN(2000, deadline_ms / 4));
    }
    // (its startup time, a just-registered app's, half the deadline at most)
    atspi_set_timeout(call_ms, deadline_ms > 0 ? MAX(call_ms, MIN(4000, deadline_ms / 2)) : 4000);

    int any = 0;
    char *toolkit = NULL;
    GPtrArray *apps = apps_of(pid, &any, &toolkit);
    // Turned on just now: a Qt app registers again (with its tree) a moment later, an AccessKit one for
    // the first time.
    for (double end = now() + 3; was_off && apps->len == 0 && now() < end;) {
        g_ptr_array_unref(apps);
        for (double t = now() + 0.1; now() < t;) {
            if (!g_main_context_iteration(NULL, FALSE)) g_usleep(10000);
        }
        apps = apps_of(pid, &any, toolkit ? NULL : &toolkit);
    }
    if (apps->len == 0 && qt == QT_OK) return text_only();
    // (#542: an app that did not answer, with a deadline's short calls, is the outer timeout's 124 as
    // before: busy or hung, not "no window")
    if (apps->len == 0 && noreply) return no_reply_exit();
    if (apps->len == 0) {
        if (any) fprintf(stderr, "no accessibility tree: its application (pid %ld) is on the bus with no window under it\n", pid);
        else if (chromium_like(pid)) {
            // (#471) the command that starts it again with the flag, its program by name
            // (its exe: Chromium rewrites its own cmdline, as one line of all its words)
            char f[64];
            snprintf(f, sizeof f, "/proc/%ld/exe", pid);
            char *cl = g_file_read_link(f, NULL);
            const char *prog = "CMD";
            if (cl && cl[0]) {
                const char *slash = strrchr(cl, '/');
                prog = slash ? slash + 1 : cl;
            }
            // (#551) one with the flag already started before the bus was on (the first tree turns it
            // on, as omabox run does before a command with the flag): the same command again joins.
            if (has_a11y_flag(pid))
                fprintf(stderr, "no accessibility tree: pid %ld, a Chromium or Electron app with "
                        "--force-renderer-accessibility, started before the box's accessibility bus was on, "
                        "so it never joined it (it is on now): start it again: omabox stop %ld, then the same "
                        "omabox run\n", pid, pid);
            else
                fprintf(stderr, "no accessibility tree: pid %ld, a Chromium or Electron app, is not on the box's "
                        "accessibility bus: start it again with the flag: omabox stop %ld, then omabox run -d -- %s "
                        "--force-renderer-accessibility ARG...\n", pid, pid, prog);
            g_free(cl);
        }
        // (finding 903) one possibility, not the reason: a program that draws its own UI with no
        // accessibility library (a native shell, a game) publishes nothing anywhere.
        else if (no_sre) fprintf(stderr, "no accessibility tree: pid %ld is not on the box's accessibility bus: a program "
                                 "that draws its own UI may publish none at all; or, an egui/winit app on AccessKit before "
                                 "accesskit_unix 0.22, it never joins it here: it waits for ScreenReaderEnabled, which "
                                 "at-spi2-core 2.61 and later do not have\n", pid);
        else fprintf(stderr, "no accessibility tree: pid %ld is not on the box's accessibility bus\n", pid);
        return 3;
    }

    AtspiAccessible *win = NULL;
    int rc = opt_layer ? layer_frame(apps, pid, &win) : window_frame(apps, title, &win);
    if (rc && qt == QT_OK && !(rc == 5 && !qwin.items->len)) return text_only();
    if (rc && noreply) return no_reply_exit();
    if (rc == 5 && act_verb != VERB_NONE) return act_run(); // (nothing there: gone)
    if (rc == 5 && opt_controls) { // (a layer that publishes nothing: no controls)
        fputs("[]\n", stdout);
        return 0;
    }
    if (rc) {
        // (rc 5, an empty frame: said with why no text is read instead, or that it shows none)
        if (frame_why->len && frame_why->str[frame_why->len - 1] == '\n') g_string_truncate(frame_why, frame_why->len - 1);
        if (rc == 5 && qt == QT_OK) g_string_append(frame_why, ", and it shows no text");
        else if (rc == 5 && qt_why) g_string_append_printf(frame_why, "; %s", qt_why);
        if (frame_why->len) fprintf(stderr, "%s\n", frame_why->str);
        return rc;
    }

    // A Chromium or Electron frame's attributes, asked, wake its page (#544): one started without
    // --force-renderer-accessibility while the bus was on joins with its browser views only, and
    // reading the frame's attributes turns its page's tree on (its children, asked alone, never do).
    // With the flag it is on already; the call is one more, and changes nothing.
    chromium = toolkit && !strcasecmp(toolkit, "Chromium");
    gtk3 = toolkit && !strcmp(toolkit, "gtk"); // (GTK 4 says GTK)
    // (the window's own application: a Quickshell process has an empty GTK one beside its Qt one)
    AtspiAccessible *own = atspi_accessible_get_application(win, NULL);
    char *own_kit = own ? atspi_accessible_get_toolkit_name(own, NULL) : NULL;
    qt_app = own_kit && !strcasecmp(own_kit, "Qt");
    if (own && own_kit && !qt_app) own_line(own->parent.app);
    g_free(own_kit);
    if (own) g_object_unref(own);
    if (chromium) {
        GError *e = NULL;
        GHashTable *h = atspi_accessible_get_attributes(win, &e);
        no_answer(e);
        g_clear_error(&e);
        if (h) g_hash_table_unref(h);
    }
    noreply = 0; // (what another app or the search for the window left unanswered is not this read's)
    if (click) {
        if (win_w > 0) clip[0] = clip[1] = 0, clip[2] = win_w, clip[3] = win_h, have_clip = 1;
        walk(win, 0, "", NULL);
        if (!opt_layer) walk_popups(apps, win);
        if (qt == QT_OK) qtext_emit();
        walk_cut_note();
        return pick();
    }
    if (opt_controls && win_w > 0) clip[0] = clip[1] = 0, clip[2] = win_w, clip[3] = win_h, have_clip = 1;
    walk(win, 0, "", NULL);
    if (!opt_layer) walk_popups(apps, win);
    if (act_verb != VERB_NONE) return act_run();
    if (qt == QT_OK) qtext_emit();
    if (opt_json || opt_controls) g_string_append(out, out->len ? "]\n" : "[]\n");
    if (opt_texts) printf("{\"controls\": %s, \"texts\": %s}\n", out->str, texts->len ? g_string_append_c(texts, ']')->str : "[]");
    else fputs(out->str, stdout);
    // Chromium and Electron export the page only when started with --force-renderer-accessibility, or
    // woken (above); a short page whose document was read is just short.
    if (chromium && (opt_controls ? nodes : lines) <= 3 && !saw_document)
        fprintf(stderr, "omabox-tree: a Chromium or Electron window shows its page in the tree only when "
                        "started with --force-renderer-accessibility\n");
    if (truncated) fprintf(stderr, "omabox-tree: stopped at %d nodes (or %d children of one)\n", BUDGET, MAX_CHILDREN);
    text_cut_note();
    walk_cut_note();
    int rf = found_or_not();
    // (#597 step 3: one stable line the CLI matches whole, its words above for people)
    if (cut_short()) fputs("omabox-tree: read: cut\n", stderr);
    return rf;
}

// Whether the walk did not read all there is: what it does not hold is then not known to be gone. A
// call left without a reply counts even where the walk went on (#603): that node's name was lost.
static int cut_short(void) { return truncated || late || stalled || noreply; }

// An app's open menus that are top-levels of their own (#543): GTK 3's context and menu-bar menus,
// a nameless showing `window` beside the frame, holding a menu. Walked after the frame as its own
// nodes (their extents take the window's offset, extents()), so --find, --click and wait tree see
// them. GTK 4 popovers and Qt menus stay under the frame and are read there.
static int has_menu(AtspiAccessible *a) {
    gint n = child_count(a);
    for (int i = 0; i < MIN(n, 4); i++) {
        AtspiAccessible *c = child_at(a, i);
        if (!c) continue;
        char *r = role_of(c);
        int m = !strcmp(r, "menu") || !strcmp(r, "popup menu");
        g_free(r);
        g_object_unref(c);
        if (m) return 1;
    }
    return 0;
}
static void walk_popups(GPtrArray *apps, AtspiAccessible *win) {
    for (guint k = 0; k < apps->len && !stalled && !late; k++) {
        AtspiAccessible *app = apps->pdata[k];
        gint n = child_count(app);
        for (int i = 0; i < MIN(n, 64) && !stalled && !late && !tgt.found; i++) {
            AtspiAccessible *c = child_at(app, i);
            if (!c) continue;
            char *r = role_of(c), *nm = name_of(c, 80);
            AtspiStateSet *ss = atspi_accessible_get_state_set(c);
            int showing = ss && atspi_state_set_contains(ss, ATSPI_STATE_SHOWING);
            if (ss) g_object_unref(ss);
            if (c != win && !strcmp(r, "window") && !*nm && showing && has_menu(c)) walk(c, 1, "", NULL);
            g_free(r);
            g_free(nm);
            g_object_unref(c);
        }
    }
}

// The app did not answer in time before its window was found: timeout's 124, as the outer timeout
// gave it before the tool had a deadline of its own.
static int no_reply_exit(void) {
    fprintf(stderr, "omabox-tree: the app did not answer in time (a call got no reply in %d ms)\n", call_ms);
    return 124;
}

// A walk cut short by time (#532, #542): what it read is printed, and said to be partial.
static void walk_cut_note(void) {
    if (stalled)
        fprintf(stderr, "omabox-tree: the app stopped answering mid-read (a call got no reply in %d ms): "
                        "what it read before that (%d nodes)\n", call_ms, nodes);
    else if (late)
        fprintf(stderr, "omabox-tree: stopped at its deadline (%d ms): what it read in time (%d nodes)\n",
                deadline_ms, nodes);
    else if (noreply)
        fprintf(stderr, "omabox-tree: a call got no reply in %d ms: a name or a text may be missing from what it read "
                        "(%d nodes)\n", call_ms, nodes);
}

// What the text view left out, on one line of stderr (#567, #659): its marks, a `[+N more: ...]` line and an
// ellipsis, are on stdout, where a `| grep` drops them.
static void text_cut_note(void) {
    int strings = cut_names + cut_texts + cut_vals;
    if (!cut_lists && !strings) return;
    const char *sep = "omabox-tree: ";
    if (cut_lists) {
        fprintf(stderr, "%s%d list%s cut at %d rows (+%d not read)", sep, cut_lists, cut_lists == 1 ? "" : "s", LIST_CAP, cut_rows);
        sep = ", ";
    }
    const struct { int n; const char *what; int at; } S[] = {{cut_names, "name", NAME_W}, {cut_texts, "text", NAME_W}, {cut_vals, "value", VALUE_W}};
    for (size_t i = 0; i < G_N_ELEMENTS(S); i++) {
        if (!S[i].n) continue;
        fprintf(stderr, "%s%d %s%s cut at %d characters", sep, S[i].n, S[i].what, S[i].n == 1 ? "" : "s", S[i].at);
        sep = ", ";
    }
    const char *it = strings == 1 ? "it" : "them";
    char whole[32] = "whole";
    if (cut_full) snprintf(whole, sizeof whole, "(at most %d characters)", FULL);
    if (!strings) fputs(": --find TEXT, or --all, reads them\n", stderr);
    else if (cut_lists) fprintf(stderr, ": --json prints all of it %s, --find TEXT looks in all of it\n", whole);
    else if (find) fprintf(stderr, ": --json prints %s %s\n", it, whole);
    else fprintf(stderr, ": --json prints %s %s, --find TEXT matches %s whole\n", it, whole, it);
}

// What a read ends with: exit 1 when --find matched nothing.
static int found_or_not(void) {
    if (find && !matched) {
        fprintf(stderr, "omabox-tree: nothing in the %s%s holds \"%s\" (%d lines)\n", cut_short() ? "part of the " : "",
                cut_short() ? (opt_layer ? "layer read" : "window read") : opt_layer ? "layer" : "window", find, lines);
    }
    // (for the CLI, matched whole)
    if (find && !matched) fputs("omabox-tree: find: to the end\n", stderr);
    // (a line of its own, which `wait tree` matches: Reading.long)
    if (texts_left)
        fprintf(stderr, "omabox-tree: %d long text%s not looked through to the end (--find looks through %d characters of them)\n",
                texts_left, texts_left == 1 ? "" : "s", TEXT_MOST);
    return find && !matched;
}
