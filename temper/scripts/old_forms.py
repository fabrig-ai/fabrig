"""Tree forms for the shared repository ratchet; run from this tree's root."""
from pathlib import Path
import re
import runpy
import sys

ENGINE = runpy.run_path(str(Path(__file__).resolve().parents[2] / 'tools/old_forms/old_forms.py'))

FORMS = {
    'max_out': re.compile(r'\b\w*(?:max_out|MAX_OUT)\w*\b'),
    'JournalRoom': re.compile(r'\bJournalRoom\b'),
    'takes': re.compile(r'\.takes\(&'),
    'worst_case': re.compile(r'\b\w*worst_case\w*\b'),
    # Methods reached through the core, including outbox numbering through its counters
    # (temper/docs/design/draft/jig-domain-api.md, 16, count 3).
    'core_call': re.compile(
        r'\bcore(?:\s*\(\s*\)|_mut\s*\(\s*\))?\s*\.\s*'
        r'(?!(?:core|core_mut)\s*\()[a-z_]\w*\s*\('
        r'|\.\s*(?:reserve_connector_candidate|keep_connector_candidate|connector_candidate_ceiling|'
        r'retain_connector_candidates)\s*\('
        r'|\bfresh\s*\([^,;]+,\s*(?:crate\s*::\s*)?Family\s*::\s*ConnectorRow\s*,?\s*\)'
    ),
    # State reached through the core (temper/docs/design/draft/jig-domain-api.md, 16, count 4).
    'child_state': re.compile(
        r'\bcore(?:\s*\(\s*\)|_mut\s*\(\s*\))?\s*\.\s*'
        r'(?:accounts|authority|brief|fleet|notes|people|tasks|views)\b'
    ),
    # Events made in a root (temper/docs/design/draft/jig-domain-api.md, 16, count 5).
    'child_event': re.compile(r'\b(?:jig_domain_)?(?:tasks|fleet|people)::Event::\w+'),
}
ROOT_SOURCE = re.compile(
    r'^(?!.*(?:/(?:tests|fuzzy)/|/(?:tests[^/]*|fuzzy)\.rs$))'
    r'crates/temper-engine-domain/src/'
)
INCLUDE = {'core_call': ROOT_SOURCE, 'child_state': ROOT_SOURCE, 'child_event': ROOT_SOURCE}
EXEMPT = {
    'max_out': {
        # The kernel's submission bounds stay at its edges.
        name: ('io', 'skein_io')
        for name in ('MAX_OUT_DOWN', 'MAX_OUT_UP', 'MAX_OUT_RESUME', 'MAX_OUT_FIRE')
    },
}
BASELINE = Path('scripts/old-forms.txt')
HEADER = (
    "# Uses of the old forms (skein's docs/foundation/programming-model.md, 6.3): each count may only fall.\n"
    '# Lower them with `python3 -I -B scripts/old_forms.py --write`; '
    'a count rises only with a `# Raised:` line saying who and why.\n'
)
RULE = (
    "Uses of the old forms may only fall (skein's docs/foundation/programming-model.md, 6.3): "
    'new code takes the new forms (Queue::uncapped, Journal::uncapped, decide, backlog), '
    'or removes as many old uses as it adds.'
)
MARKERS = {
    'max_out': ('max_out', 'MAX_OUT'), 'JournalRoom': ('JournalRoom',),
    'takes': ('takes',), 'worst_case': ('worst_case',),
    'core_call': ('core', 'connector_candidate', 'ConnectorRow'),
    'child_state': ('core',), 'child_event': ('Event',),
}
WORDS = ('max_out', 'JournalRoom', 'worst_case')
COMMENT_FORMS = {
    'actual': ENGINE['banned_word']('actual'),
    'genuine': ENGINE['banned_word']('genuine'),
}

without_comments = ENGINE['without_comments']


def counts():
    return ENGINE['counts'](globals())


def main():
    return ENGINE['main'](globals())


if __name__ == '__main__':
    sys.exit(main())
