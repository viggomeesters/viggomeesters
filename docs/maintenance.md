# Profile maintenance

## Activity card

The card on the profile is a committed snapshot, `assets/activity.svg`, drawn by the small Rust program in [`tools/activity-card`](../tools/activity-card). It uses the toy-block look and palette of [viggomeesters.com](https://viggomeesters.com): a paper background, pastel blocks with a darker bottom edge. The same card is shown on light and dark GitHub themes. There is no hosted process, GitHub Action or scheduled refresh.

### What it shows

- **Contributions in the past year, longest streak and busiest day** come from GitHub's contribution calendar. Contributions are attributed activity of every kind (commits, pull requests, issues, reviews), not a commit count. The calendar can include private contributions, which the public profile already shows as anonymous daily counts while the profile setting "Private contributions" is on (verified on 13 December 2026: the public page reports the same total). If that setting is turned off, do not refresh the card from an owner token.
- **The name** is spelled in letter blocks, in the colour order of the site.
- **The skyline** has one tower per week, coloured by month. The flag marks the week with the most contributions. A tower is one to seven blocks high: the active weeks of the period are split into seven equally large groups by their weekly total. GitHub's own levels are relative to the busiest day, which flattens the picture when one day is extreme.
- **Languages** are byte shares across public, owned, non-fork repositories. They describe repository contents, not proficiency or time spent.

The query in [`tools/activity-card/query.graphql`](../tools/activity-card/query.graphql) asks for daily counts and language sizes only. It requests no repository names, so none can appear in the card.

### Animation

One loop takes 18 seconds:

1. The name drops in as letter blocks, as on the site.
2. A dump truck drives along the ground line with its bed tipped up, loaded with the same blocks. They spill from the open tailgate and arc into place, one tower per week, and each tower sways briefly once it stands.
3. Meanwhile the three numbers roll up like an odometer, from zero to their real value.
4. A flag lands on the busiest week. The finished card stays for about ten seconds, then the blocks fade out ahead of the truck's next pass.

It is plain CSS inside the SVG, which GitHub plays in a README image; there is no script and no GIF. The animation plays for every reader, also with reduced motion enabled; that is the owner's choice of 13 December 2026, and the card has no `prefers-reduced-motion` rule. While the numbers roll, the real values are not readable; they are always in the image description. Without animation support the finished card with the real numbers is shown still and the truck stays out of view.

### Refresh

```sh
scripts/refresh.sh
```

This fetches the data with the existing `gh` login, renders the card into `assets/` and prints the three headline numbers. Then:

1. Update the numbers in the image description and the snapshot date in `README.md`.
2. Run `scripts/check.sh`.
3. Look at the card in a browser, on a dark and a light background, and watch one full animation loop.
4. Review the diff through an Issue and a pull request.

Enable the pre-push hook once per clone with `git config core.hooksPath .githooks`; it runs `scripts/check.sh`. Do not create a token or widen scopes for a refresh. Build output goes to `~/.cache/viggomeesters/`, outside the repository.

### History

Until 13 December 2026 the profile showed a render of lowlighter/Metrics v3.34 with a local public-only patch. That render, its patch and its licence notice were removed when an own card replaced it; they remain in the Git history. The first own card was a flat calendar in a dark and a light variant; the animated block card replaced it the same day.
