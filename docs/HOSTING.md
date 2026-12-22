# Hosting the relay on Google Cloud

This puts the [Brigantine Relay](RELAY.md) on a small Google Cloud machine that's always on, at your own address with HTTPS. The examples use `relay.example.com`; use your own wherever you see it.

**What it costs.** The machine (`e2-micro`), its 30 GB standard disk and the backups fit in Google's [free tier](https://docs.cloud.google.com/free/docs/free-cloud-features). Its public IPv4 address does not: Google [charges $0.005 an hour](https://cloud.google.com/vpc/network-pricing), about **$3.65 a month**. More than 1 GB of outgoing traffic a month also costs a little.

You need a Google Cloud account with billing set up, a domain whose DNS you can edit, and this repo on GitHub.

## 1. Build the relay's image

The free machine is too small to compile the relay, so GitHub does it.

1. On the repo's GitHub page, open **Actions ▸ Relay image ▸ Run workflow**.
2. When it finishes, open your GitHub profile's **Packages** tab, then **brigantine-relay ▸ Package settings**. If it's private, change its visibility to public so the machine can download it. It holds only the program: no settings, room or passwords.

## 2. Make the machine

Open [Cloud Shell](https://shell.cloud.google.com) and choose the project to use. This lists the ones you have; if there are none, [create one](https://console.cloud.google.com/projectcreate) first. The project needs [billing linked](https://console.cloud.google.com/billing/projects).

```sh
gcloud projects list
```

```sh
gcloud config set project YOUR-PROJECT-ID
```

Then paste these one block at a time, in the same Cloud Shell session. The free tier only covers `us-west1`, `us-central1` and `us-east1`.

```sh
REGION=us-central1
BUCKET="brigantine-backup-$(gcloud config get-value project)"
gcloud services enable compute.googleapis.com storage.googleapis.com
gcloud compute addresses create brigantine --region=$REGION
```

```sh
gcloud compute instances create brigantine \
  --zone=$REGION-a --machine-type=e2-micro \
  --image-family=debian-12 --image-project=debian-cloud \
  --boot-disk-size=30GB --boot-disk-type=pd-standard \
  --address=brigantine --tags=brigantine --scopes=default,storage-rw
gcloud compute firewall-rules create brigantine-web \
  --allow=tcp:80,tcp:443,udp:443 --target-tags=brigantine
```

`pd-standard` matters: other disk types aren't free.

Then a private bucket for backups, which deletes them after 30 days:

```sh
echo '{"rule":[{"action":{"type":"Delete"},"condition":{"age":30}}]}' > lifecycle.json
gcloud storage buckets create gs://$BUCKET --location=$REGION \
  --uniform-bucket-level-access --public-access-prevention --lifecycle-file=lifecycle.json
NUMBER=$(gcloud projects describe $(gcloud config get-value project) --format='value(projectNumber)')
gcloud storage buckets add-iam-policy-binding gs://$BUCKET \
  --member=serviceAccount:$NUMBER-compute@developer.gserviceaccount.com --role=roles/storage.objectUser
echo "Bucket: $BUCKET"
gcloud compute addresses describe brigantine --region=$REGION --format='value(address)'
```

## 3. Point the domain at it

Where your domain's DNS is managed, add an `A` record for the relay's name with the address the last command printed. Check that it works before going on, since the HTTPS certificate depends on it:

```sh
dig +short relay.example.com
```

If your DNS is at Cloudflare, set the record to **DNS only**.

## 4. Start the relay

Sign in to the machine from Cloud Shell:

```sh
gcloud compute ssh brigantine --zone=us-central1-a
```

On the machine, download the setup files and prepare it. This adds 2 GB of swap, Docker and a nightly backup:

```sh
sudo apt-get update && sudo apt-get install -y git
git clone --depth 1 https://github.com/YOUR-GITHUB-NAME/brigantine.git
cd brigantine/deploy
sudo ./setup.sh
sudo nano .env
```

In `.env`, set `DOMAIN`, `RELAY_IMAGE` (with your GitHub name in lower case) and `BACKUP_BUCKET`. Then:

```sh
sudo docker compose up -d
sudo docker compose logs relay
```

The log has a link for choosing the admin password. It works once, for a day; `sudo docker compose exec relay entrypoint.sh admin` makes another. If the page doesn't open, `sudo docker compose logs caddy` says why, usually because the DNS isn't ready.

## 5. Set up the room

**Moving from a relay on your PC.** This keeps the history, room, Discord settings and people.

1. Stop the relay on the PC, and leave it off: two relays would announce everything twice.
2. From its folder, copy the database: `brigantine-relay relay.toml backup relay.sqlite`
3. In Cloud Shell, use **⋮ ▸ Upload** for `relay.sqlite`, then run `gcloud compute scp relay.sqlite brigantine: --zone=us-central1-a`
4. On the machine, in `brigantine/deploy`: `sudo ./restore.sh ~/relay.sqlite && rm ~/relay.sqlite`

The admin password moves too. Links for players start with the new address, so share the link on the admin page's **Room** tab again.

**Starting fresh.** Open `https://relay.example.com/admin` and fill in the **Room** and **Discord** tabs.

**Logic.** Either way, on the **Logic** tab upload the apworlds the seed was made with, for games that don't come with Archipelago, and any YAMLs. Use exactly the same versions. Universal Tracker and the bridge are already in the image. Then choose **Restart logic**.

## Looking after it

Run these in `brigantine/deploy` on the machine.

| To | Run |
| --- | --- |
| Update | Run the GitHub build again, then `sudo docker compose pull && sudo docker compose up -d && sudo docker image prune -f` |
| See what's recorded | `sudo docker compose exec relay entrypoint.sh stats` |
| Back up now | `sudo ./backup.sh` |
| Check the nightly backup | `systemctl status brigantine-backup` |
| Restore a backup | `gcloud storage cp gs://BUCKET/relay-DATE.tar.gz . && sudo ./restore.sh relay-DATE.tar.gz` |
| Let another computer run updates | See below |
| Check memory | `free -m` and `sudo docker stats --no-stream` |

**Updates from another computer.** `remote.sh` lets one SSH key run `status`, `stats`, `logs`, `update` and `backup`, and nothing else. On that computer, make a key with `ssh-keygen -t ed25519 -f ~/.ssh/brigantine_relay`. On the machine, run `sudo ./remote.sh allow "PUBLIC KEY"` with the contents of the `.pub` file. Then `ssh -i ~/.ssh/brigantine_relay USER@relay.example.com update` works. `sudo ./remote.sh revoke` takes the access away.

- **Backups are private.** They hold the Discord webhook, room passwords and chat, so never make the bucket public.
- **If memory runs short,** remove apworlds the room doesn't use, or turn logic off by adding `enabled = false` under `[logic]` in a copy of `relay.toml` and mounting it over `/etc/brigantine/relay.toml`. Announcements then come from players who have Brigantine open.
- **A new Archipelago version:** change the versions and checksums at the top of the `archipelago` part of `deploy/Dockerfile`, then build again.
- **Taking it down:** delete the machine *and* release the `brigantine` address. An address kept without a machine costs more, not less.
