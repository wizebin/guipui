# The website

`build.sh` makes all of it, into `examples/target/site`. `push.sh` puts that up. The front page is
[an example](../examples/home) like the others, and what isn't drawn by guipui is in `pages`.

## Where it's kept

`hosting.yml` makes one private bucket, one distribution, the certificate and the names. The distribution picks a folder
by the name it's asked for: `home` for the domain itself, `examples/...` for each example, and `docs` under `/docs/`.
A new example has to be added to the list there and to the one in `build.sh`.

## How GitHub puts it up

`.github/workflows/website.yml` does it after a push to main. No key to AWS is kept anywhere. GitHub vouches for the job,
and AWS gives it 15 minutes with a role from `deployer.yml` that can write and delete in those three folders, list the
bucket, and empty the distribution's cache.

- AWS checks the repository and its owner by id as well as name, the branch, the workflow file and the environment.
- What builds the site runs the code of every dependency, so it's a job of its own that can't reach AWS.
- Pull requests never start it.
- The bucket keeps what was replaced or deleted for 30 days, and the role can't touch that.

To set it up, in this order:

1. Make an environment called `website`. Let only the branch `main` deploy to it, and don't let administrators skip that.
   Someone can be asked to approve each time as well.
2. Make the stack in `deployer.yml`. `gh api repos/OWNER/REPOSITORY --jq '.id, .owner.id'` says the ids.
3. Add `SITE_ROLE`, `SITE_BUCKET` and `SITE_DISTRIBUTION` as secrets of that environment, not of the repository.
4. Protect main from force pushes and deletion, make the default token read only, and require actions to be pinned to a
   full commit.
