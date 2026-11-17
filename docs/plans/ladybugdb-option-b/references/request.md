lets build a plan to implement option B using momotron techniques, build the plan, bring it through all the reviews to my final approval

Earlier operator constraints retained:

lets do spikes to test the options as recommended; recognize that pim could have multiple parallel calls per work-session/repo and i am ok with multiple instances of pim working against different databases/repos .. so we need to be sure the solution has a strategy to allow pim to have multiple instances/db and each instance able to handle multiple client-like connections .. beads grappled with a similar problem i think as it moved back/forth between dolt servers vs serverless models to support multiple parallel worktrees

Initial objective: investigate LadybugDB as the default backend for in-memory and storage, dropping SQLite. Option B is explicit immutable PIM journal records and a rebuildable graph within one LadybugDB transaction. This request authorizes plan authoring and reviews, not product execution, final approval, publishing, migration or destruction of existing stores.
