# Profile maintenance

## Activity card

The card on the profile is a committed snapshot, drawn by the small Rust program in [`tools/activity-card`](../tools/activity-card). It comes in two variants, `assets/activity-dark.svg` and `assets/activity-light.svg`; the README lets GitHub pick the one that matches the reader's colour scheme. There is no hosted process, GitHub Action or scheduled refresh.

### What it shows

- **Contributions in the past year, longest streak and busiest day** come from GitHub's contribution calendar. Contributions are attributed activity of every kind (commits, pull requests, issues, reviews), not a commit count. The calendar can include private contributions, which the public profile already shows as anonymous daily counts while the profile setting "Private contributions" is on (verified on 13 December 2026: the public page reports the same total). If that setting is turned off, do not refresh the card from an owner token.
- **Calendar shades** are quartiles of the active days in the period, so the four shades are spread across ordinary days. GitHub's own levels are relative to the busiest day, which flattens the picture when one day is extreme.
- **Languages** are byte shares across public, owned, non-fork repositories. They describe repository contents, not proficiency or time spent.

The query in [`tools/activity-card/query.graphql`](../tools/activity-card/query.graphql) asks for daily counts and language sizes only. It requests no repository names, so none can appear in the card.

### Refresh

```sh
scripts/refresh.sh
```

This fetches the data with the existing `gh` login, renders both variants into `assets/` and prints the three headline numbers. Then:

1. Update the numbers in the image description and the snapshot date in `README.md`.
2. Run `scripts/check.sh`.
3. Look at both variants in a browser, on a dark and a light background.
4. Review the diff through an Issue and a pull request.

Enable the pre-push hook once per clone with `git config core.hooksPath .githooks`; it runs `scripts/check.sh`. Do not create a token or widen scopes for a refresh. Build output goes to `~/.cache/viggomeesters/`, outside the repository.

### History

Until 13 December 2026 the profile showed a render of lowlighter/Metrics v3.34 with a local public-only patch. That render, its patch and its licence notice were removed when this card replaced it; they remain in the Git history.
