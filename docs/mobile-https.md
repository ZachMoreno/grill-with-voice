# Mobile Access over HTTPS

Mobile browsers (Android Chrome, iOS Safari) only enable `navigator.mediaDevices.getUserMedia` (microphone) and `navigator.wakeLock` on **secure contexts** (`https://` or `http://localhost`).

`grill-voice serve` binds to `127.0.0.1:4190` by default and stays transport-agnostic. Pick whichever HTTPS bridge fits your setup:

## Option 1: Tailscale Serve (Fastest, Zero Cert Setup)

If your workstation and phone are on the same Tailnet:

```bash
# Terminal 1: start the local voice daemon
grill-voice serve

# Terminal 2: expose over automatic Tailnet HTTPS
tailscale serve https / http://127.0.0.1:4190
```

Open `https://<your-machine>.<your-tailnet>.ts.net` on your phone, tap **Add to Home Screen** to install the PWA, and grant microphone permission once.

## Option 2: Local LAN HTTPS with Caddy + mkcert

If you want purely local Wi-Fi access with no VPN:

```bash
mkcert -install
mkcert grill.local 192.168.1.50
```

Run Caddy in front of `grill-voice`:

```caddyfile
https://192.168.1.50:8443 {
    tls ./grill.local+1.pem ./grill.local+1-key.pem
    reverse_proxy 127.0.0.1:4190
}
```

Install the `mkcert` root CA (`rootCA.pem`) on your mobile device so Chrome/Safari trusts the local certificate.

## Option 3: Cloudflare Quick Tunnel (Temporary Dev Testing)

```bash
cloudflared tunnel --url http://127.0.0.1:4190
```

> Note: Public tunnels expose your local daemon URL while running—prefer Tailscale Serve or local LAN TLS for daily use.

## Bluetooth Earbuds & Walking Mode

Once installed as a PWA over HTTPS:
* **Wake Lock** keeps the screen awake while a round is active.
* **MediaSession** hooks let you tap your Bluetooth earbud play/pause button to barge-in (stop TTS playback) or toggle microphone listening while walking.
