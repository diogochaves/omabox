// omabox-tree --controls (#597, NOTES finding 927): which nodes are controls, and how a press on one
// would go. Pure (no bus), so t_unit_tree_controls checks them by compiling this header alone.
//
// Rule 1: a control is known by its role, never by having an action (Chromium puts doDefault on every
// node, GTK 4 eight actions on every label). A text, entry or password field only when EDITABLE; a
// table cell only when SELECTABLE or FOCUSABLE.
// Rule 2: a press takes the first of the names below, compared without case (Qt says `Press`); every
// other name is never taken (doDefault, clickAncestor, showContextMenu, Set Focus, Show Menu,
// increase/decrease, a name with a dot: GTK 4's clipboard.copy and the like).
// Rule 3: a row (list item, tree item, table cell) is selected through its parent's Selection; else
// by its own toggle or select; never activate or open (a double-click); else the pointer.
// Rule 4: disabled is said before anything else; a slider and a spin button are refused.
#ifndef OMABOX_TREE_CONTROLS_H
#define OMABOX_TREE_CONTROLS_H

#include <string.h>
#include <strings.h>

static const char *const CONTROL_ROLES[] = {"button", "push button", "push button menu", "toggle button",
    "check box", "radio button", "switch", "combo box", "spin button", "slider", "link", "menu item",
    "check menu item", "radio menu item", "page tab", "list item", "tree item", NULL};
static const char *const FIELD_ROLES[] = {"text", "entry", "password text", NULL};
static const char *const ROW_ROLES[] = {"list item", "tree item", "table cell", NULL};
// The rows, tabs and dialogs a control is said to sit in (its `in`).
static const char *const IN_ROLES[] = {"list item", "table row", "tree item", "page tab", "dialog", "alert", NULL};

static inline int ctl_in_set(const char *s, const char *const *set) {
    for (; *set; set++)
        if (!strcmp(s, *set)) return 1;
    return 0;
}

// Rule 1: whether a node of ROLE, with those states, is a control.
static inline int ctl_is_control(const char *role, int editable, int selectable, int focusable) {
    if (ctl_in_set(role, CONTROL_ROLES)) return 1;
    if (ctl_in_set(role, FIELD_ROLES)) return editable;
    if (!strcmp(role, "table cell")) return selectable || focusable;
    return 0;
}
// A combo box's options, as rule 7 looks for them under it.
static const char *const OPTION_ROLES[] = {"menu item", "check menu item", "radio menu item", "list item", "option",
    "tree item", "table cell", NULL};

// #597 step 6: whether a control of ROLE that sits under a combo box is one of its own (nothing to press
// on its own: GTK 4's toggle button named by the choice, Qt Quick's text that shows it), given whether
// the node is a field one can type in (EDITABLE, neither disabled nor READ_ONLY: Qt Quick's shown
// choice is disabled), whether the combo is EDITABLE (an input with suggestions, whose field is a real
// one), and whether the combo is open (it or its toggle button EXPANDED) or the option itself SHOWING.
// GTK 3's combo with an entry is not EDITABLE itself; its entry is a field one types in. An option is
// listed only while it can be seen; a closed combo's are reached with press COMBO --text OPTION.
static inline int ctl_combo_part(const char *role, int typable, int combo_editable, int open_or_showing) {
    if (ctl_in_set(role, FIELD_ROLES)) return !(typable || combo_editable);
    if (ctl_in_set(role, OPTION_ROLES)) return !open_or_showing;
    return 1;
}
static inline int ctl_is_row(const char *role) { return ctl_in_set(role, ROW_ROLES); }
static inline int ctl_is_field(const char *role) { return ctl_in_set(role, FIELD_ROLES); }
static inline int ctl_refused(const char *role) { return !strcmp(role, "slider") || !strcmp(role, "spin button"); }

// Rule 2's rank of action NAME for a press (lower first), -1 for one never taken. A row takes only
// toggle and select (rule 3). A field never takes activate: it is the field's Enter (GTK 3's entry) or
// the window's default action (GTK 4's), not a press on it (rule 8).
static inline int ctl_action_rank(const char *name, int row, int field) {
    static const char *const ORDER[] = {"click", "press", "activate", "toggle", "check", "uncheck", "jump", "open", "select", NULL};
    static const int RANK[] = {0, 1, 2, 3, 4, 4, 5, 6, 7};
    if (!name || !*name || strchr(name, '.')) return -1;
    for (int i = 0; ORDER[i]; i++) {
        if (strcasecmp(name, ORDER[i])) continue;
        if (row && strcasecmp(name, "toggle") && strcasecmp(name, "select")) return -1;
        if (field && !strcasecmp(name, "activate")) return -1;
        return RANK[i];
    }
    return -1;
}

// The index among NAMES (N of them) of the action a press takes, -1 for none.
static inline int ctl_pick_action(const char *const *names, int n, int row, int field) {
    int best = -1, best_rank = 1000;
    for (int i = 0; i < n; i++) {
        int r = ctl_action_rank(names[i], row, field);
        if (r >= 0 && r < best_rank) best = i, best_rank = r;
    }
    return best;
}

enum ctl_how { HOW_ACTION, HOW_SELECT, HOW_POINTER, HOW_DISABLED, HOW_REFUSED };
static const char *const HOW_WORD[] = {"action", "select", "pointer", "disabled", "refused"};

// Rules 3 and 4: how a press on a control of ROLE goes, given whether it is disabled, whether its
// parent has a Selection, and the action ctl_pick_action chose (-1 none).
static inline enum ctl_how ctl_how_of(const char *role, int disabled, int parent_selects, int action) {
    if (disabled) return HOW_DISABLED;
    if (ctl_refused(role)) return HOW_REFUSED;
    if (ctl_is_row(role) && parent_selects) return HOW_SELECT;
    return action >= 0 ? HOW_ACTION : HOW_POINTER;
}

// --act (#597 step 3, NOTES finding 929): the one thing the helper does to a control.
enum ctl_verb { VERB_NONE = -1, VERB_PRESS, VERB_SELECT, VERB_FILL, VERB_READ, VERB_CHOOSE_SELECTION, VERB_CHOOSE_OPTION,
                VERB_OPEN, VERB_PLACE, VERB_FOCUS, VERB_SCROLL };
static const char *const VERB_WORD[] = {"press", "select", "fill", "read", "choose-selection", "choose-option", "open",
    "place", "focus", "scroll", NULL};
static inline enum ctl_verb ctl_verb_of(const char *s) {
    for (int i = 0; s && VERB_WORD[i]; i++)
        if (!strcmp(s, VERB_WORD[i])) return (enum ctl_verb)i;
    return VERB_NONE;
}
// Whether VERB takes --option TEXT (and needs it).
static inline int ctl_verb_option(enum ctl_verb v) {
    return v == VERB_CHOOSE_SELECTION || v == VERB_CHOOSE_OPTION;
}

// The index among NAMES (N of them, compared without case) of the first one in WANT's order, -1 for
// none. Rule 3's own action of a row ({"toggle", "select"}), rule 7's option's ({"select", "click"})
// and its combo's opener ({"open", "press", "click"}), rule 8's {"set focus"}.
static inline int ctl_pick_named(const char *const *names, int n, const char *const *want) {
    for (; *want; want++)
        for (int i = 0; i < n; i++)
            if (names[i] && !strcasecmp(names[i], *want)) return i;
    return -1;
}
static const char *const ROW_ACTIONS[] = {"toggle", "select", NULL};
static const char *const OPTION_ACTIONS[] = {"select", "click", NULL};
static const char *const OPEN_ACTIONS[] = {"open", "press", "click", NULL};
static const char *const FOCUS_ACTIONS[] = {"set focus", NULL};

// Rule 7: how well an option named NAME answers --option WANT: 2 the same, 1 the same without case
// (ASCII), 0 not. An option a person would call by another name (a nameless GTK 4 row) is named by
// its first texts before it gets here.
static inline int ctl_option_match(const char *name, const char *want) {
    if (!name || !want || !*want) return 0;
    if (!strcmp(name, want)) return 2;
    return !strcasecmp(name, want);
}

// The option to take among NAMES (N of them) for WANT: the best match, and with several as good, the
// INDEX-th of them (1 on, 0 for the first); -1 for none.
static inline int ctl_option_pick(const char *const *names, int n, const char *want, int index) {
    int best = 0;
    for (int i = 0; i < n; i++)
        if (ctl_option_match(names[i], want) > best) best = ctl_option_match(names[i], want);
    if (!best) return -1;
    int k = 0;
    for (int i = 0; i < n; i++)
        if (ctl_option_match(names[i], want) == best && ++k >= (index > 0 ? index : 1)) return i;
    return -1;
}

#endif
