# Blender with Claude: tooling for building our own assets

Researched 2026-12-13, to build an original sakura tree and a wooden footbridge in Blender and bring
them into rill as glTF. Blender 5.3.0 is installed on this machine; 5.3.1 is out.

## What exists

| Tool | What it is | Checked | Verdict |
| --- | --- | --- | --- |
| [Blender Lab MCP server](https://claude.com/connectors/blender) | Blender's own MCP server, made by Blender Lab, listed in Claude's connector directory since April 2026. Needs an add-on from `lab.blender.org/mcp-server`. | Directory page read. blender.org and projects.blender.org served a bot check, so the add-on page and source were not read. | First choice for a live bridge, once we read its add-on page. |
| [EL4CTEO/blender-skills](https://github.com/EL4CTEO/blender-skills) | 32 agent skills and 45 headless tools for Blender 5.2 LTS and 5.3, MIT, 5.8k stars, version 2.0.0. Runs a saved scene in a fresh Blender process, renders proof images and re-imports the exported GLB to check what survived. MCP optional. | README read. | Adopt. Its `blender-geometry-nodes`, `blender-game-optimization`, `blender-export-pipelines`, `blender-interchange-qa` and `blender-asset-qa` cover our path. |
| [ahujasid/mcp-for-blender](https://github.com/ahujasid/mcp-for-blender) | The community MCP server (formerly blender-mcp), about 38k stars. Runs any Python in Blender over a local socket with no authentication; imports from Poly Haven and Sketchfab; AI model generators. | Research agent read the README. | Second choice. GPL-3.0 since 2.4.0, anonymous usage telemetry on by default (`DISABLE_TELEMETRY=true` turns it off), no tagged releases, and two CVEs (CVE-2026-10661, -10662) named in search results whose details we could not read. |
| [arjun988/blender-skills](https://github.com/arjun988/blender-skills) | 94 to 95 skills, MIT, with the only `vegetation-artist` skill found. Mostly style packs. | Research agent read the page. | Skip; borrow the vegetation skill's ideas if it proves useful. |

No Anthropic-published Blender skill exists; `anthropics/skills` has none.

## How an agent should model from references

- BlenderGym ([Gu et al., CVPR 2025](https://arxiv.org/abs/2504.01786)) benchmarks vision-language agents that edit
  Blender Python to match a target scene. Even strong models struggle with tasks easy for a novice
  Blender user, and the paper finds compute is best split between generating edits and verifying
  them against renders.
- LL3M ([arXiv 2508.08228](https://arxiv.org/abs/2508.08228)) has agents write Blender code, render it and critique
  the render. Its results are qualitative.
- We adopt the loop both point to: build with a script, render from the reference photo's angle,
  compare by eye, change parameters, repeat. A tree is generated from parameters (trunk taper,
  branching, blossom density), never sculpted by hand, so each round is a parameter change.
- Headless scripts first (`blender -b --python`), from a versioned build script in the repo: it is
  repeatable and needs no open socket. A live MCP session is for when we want to watch or steer in
  the Blender window.

## Trees for real time

- Trunk and branches as a mesh with a modest triangle budget; blossoms as alpha-clipped cards or
  clusters; a vertex color or second UV set for wind sway; a lower level of detail for distance
  ([SpeedTree LOD docs](https://docs.unity3d.com/speedtree-runtime-sdk/manual/level-of-detail.html)).
- glTF: blossom material with `alphaMode` MASK and double-sided.
- Tree generators: Sapling Tree Gen (extension 0.3.6, "limited support", reports of breakage on 5.0)
  and Modular Tree (GPLv3, geometry nodes) are both unverified on 5.3. The Grove is paid. We write
  our own branching generator in Blender Python, which keeps the tree original and its parameters
  ours.

## Reference photos

Used only to guide the model, never as textures. Wikimedia Commons first, then Unsplash and Pexels;
record each photo's URL and license next to the build script.
