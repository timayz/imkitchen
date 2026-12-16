# imkitchen api chart

Deploys the api as a StatefulSet: three nodes by default, each over a store
of its own, replicating every write between them. The pictures are on each
node's volume too, or in a bucket the nodes share (`images.bucket`).
`values.yaml` says what each value does.

```sh
helm install imkitchen api/helm \
  --set secretEnv.IMKITCHEN_API__AUTH__SECRET="$(openssl rand -base64 32)"
```

## What it runs

- **A node per pod.** Pod `N` is node `N` of the cluster: its `node_id` is
  its ordinal, read from the `apps.kubernetes.io/pod-index` label
  (Kubernetes 1.28 or later). The peers are the pods' names on a headless
  service, `<fullname>-nodes`.
- **All pods start at once** (`podManagementPolicy: Parallel`), and the
  headless service publishes them before they are ready: a node is ready
  once a majority confirmed it, so they have to find each other first.
- **`/ready` is the readiness probe.** A node that takes no writes is left
  out of the service while the others serve. An upgrade replaces one pod at
  a time, each ready again before the next, and a PodDisruptionBudget keeps
  a drain from taking more than one.
- **`migrate` runs before `serve`**, as an init container, on each node's own
  volume.
- **A volume per node** (`persistence`), mounted at `/var/lib/imkitchen`: the
  store and the pictures. A node that lost its volume copies the store back
  from a peer when it starts, and takes the pictures as they are asked for.
- **The pictures in one of two places.** By default on every node's volume,
  the nodes copying them to one another on a port of the headless service
  (`cluster.imagesPort`): a picture is recorded once a majority hold it.
  With `images.bucket.name`, in a bucket of an S3-compatible service every
  node reads and writes: the volume holds the store alone, no node copies
  anything to another, and the port and its entry in the service are not
  rendered.

## What to set

- `secretEnv.IMKITCHEN_API__AUTH__SECRET`, required with more than one node,
  and the rest of the secrets (`values.yaml` lists them), or
  `existingSecret` for a Secret made elsewhere.
- `replicaCount`, once: the api has no command yet to add a node to a
  cluster that lives or to take one out. Changing it on a release that runs
  is not supported.
- `images.bucket` (`name`, `endpoint`, `region`) to keep the pictures in a
  bucket, with its key among the secrets
  (`IMKITCHEN_API__IMAGES__BUCKET__ACCESS_KEY_ID` and
  `IMKITCHEN_API__IMAGES__BUCKET__SECRET_ACCESS_KEY`). Every node of a
  volume holds the whole library, 100 to 200 GB a million pictures: past
  some thousands, a bucket. A release that kept its pictures on the volumes
  moves by a copy of one node's `/var/lib/imkitchen/images` to the bucket,
  where the files keep their names, before the value is set.
- `cluster.tls` for mutual TLS between the nodes, `sidecars` for www and
  admin, `route` to publish the api through a Gateway.
- `route.mainHostname`: the main domain of imkitchen, under whose `/api`
  the api also answers (`/api/v1/recipes` is its `/v1/recipes`), for the
  app in a browser to call its own origin.

## The image

`timayz/imkitchen:api-<version>`, built from the root of the repository:

```sh
docker build -f api/Dockerfile -t timayz/imkitchen:api-local .
```

It is pushed when a version is tagged (`.github/workflows/publish.yaml`);
the same workflow run by hand builds it and pushes nothing.
`image.tag` defaults to `api-<the chart's appVersion>`. The build starts from
`timayz/imkitchen:api-builder` (`api/builder.Dockerfile`, the Builder
workflow), which has to be there first.
