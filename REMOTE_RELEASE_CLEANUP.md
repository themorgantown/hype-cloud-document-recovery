Remote Release Cleanup Plan
===========================

Goal
- Consolidate releases around a single origin/main history and use tags for releases. Remove remote release branches that previously tracked release-based work flows.
- Ensure the repository uses a single main branch and tag-based releases only, with GitHub default branch set to main.

Scope
- Delete remote branches:
  - release/v1.1
  - release/v1.2
- Set the repository default branch to main in GitHub settings (and update local/defaults as needed).
- Align release workflow to tag-based releases from main:
  - Create a tag on a main commit (e.g., v1.3).
  - Attach release assets (zip) to the tag via GitHub release.

Proposed Steps (maintainer action)
1. Ensure main is up to date and contains the desired state.
2. Delete remote branches release/v1.1 and release/v1.2:
   - git push origin --delete release/v1.1
   - git push origin --delete release/v1.2
3. Change the GitHub default branch to main (UI or API).
4. Validate the workflow:
   - Tag a new release on main: git tag -a v1.3 -m "Release v1.3"; git push origin v1.3
   - Create a release on v1.3 with dist/Hype File Recovery 1.3.zip via UI or gh:
     - gh release create v1.3 dist/Hype File Recovery 1.3.zip --notes-file CHANGES.txt

Risks & Rollback
- If the default branch is changed to main, ensure any existing open PRs targeted to the old default are updated.
- If a mistaken branch deletion occurs, you can recreate remote branches from the latest main by pushing a local branch named release/v1.1 and pushing to origin; however, you should avoid reintroducing release branches once policy is updated.

Checklist for Maintainers
- [ ] Confirm main is the canonical baseline.
- [ ] Delete remote release branches.
- [ ] Set default branch to main.
- [ ] Document release workflow and enforce tag-based releases.
- [ ] Communicate changes to all contributors.
