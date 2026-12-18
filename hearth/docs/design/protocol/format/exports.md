Contract: how a task declares exports and another reads them across the targets of an environment; every repository written for hearth, and render's exports, depend on it.

# The IaC format: exports

Exports are the only data that crosses targets.

## Declaring

- **`exports` is a map from export name to a spec** like a setting's (`type`, `doc`, `optional`; [`schema.md`](schema.md)) and a `value`, written as one `{{ expr }}`.
- **The value is checked as a setting's is,** on each target that evaluates it: its type and form, an object's fields declared and its required ones present, a `target` that exists in the environment, a `file` the revision holds.
- **Computed from settings only:** the task's own settings and `target`. Never from another task's reads, never from another target's exports, so exports cannot form a cycle; never of type `secret`, at any depth of the type. `debian`, `tasks` and `exports` are refused in a value, and a `settings.<name>` the task does not declare is an error, as anywhere.
- **An optional export** whose expression is undefined is absent.
- The exports part holds them; a change to an export changes exactly the specs that read it.

## Reading

- **Exports are read by task, which is to say by role.** A reader declares `"reads": {"vpn": {"exports": true}}`, and its templates see `exports.vpn`: a map from target name to that target's vpn exports, for every target of the environment that has the task, itself included. Where no target has it, the map is empty.
- **Heterogeneous pairs read the same way:** mail's primary and backup, a VPN's hub and spokes. Each side exports its role, and the reader picks by it.

## Scope

- **Exports never cross an environment.** A lab target reads only lab targets' exports, and production only production's.
- **Render evaluates the exports of the environment's targets** to render any one of them: rendering stays a function of the revision and the target.

## Public halves as data

- **Secrets are never exported, but their public halves often must be:** a WireGuard public key, an SSH host key for `known_hosts`, a Syncthing device id. Render never sees a secret, so it cannot derive them.
- **So the public half is recorded in the repository** as a setting of the target that owns it, in its base-env file. For identity, the activator generates the item and reports its public half as a fact; a person or an agent records it, and the change's rendered diff shows every peer that picks it up. Until then the setting is absent, the optional export with it, and peers skip that target.

## Fleet-wide constants

- **A value every target shares is a default in `fleet.json`, not an export:** the domain, the operator's SSH keys. Exports are for what differs by target and must agree between targets.

## Example: the VPN

`tasks/vpn/task.json`:

```json
{
  "doc": "A WireGuard network between the targets of an environment, through a hub.",
  "settings": {
    "address": { "type": "string", "doc": "This target's address on the network, such as 10.0.0.2." },
    "hub": { "type": "bool", "default": false, "doc": "Whether this target relays for the others." },
    "endpoint": { "type": "string", "optional": true, "doc": "The public address peers dial, for a hub." },
    "port": { "type": "int", "min": 1, "max": 65535, "default": 51820, "doc": "The UDP port." },
    "public_key": { "type": "string", "optional": true, "doc": "This target's public key, as recorded from its secret." }
  },
  "reads": { "vpn": { "exports": true } },
  "groups": { "systemd-network": { "from": "package", "gid": 998 } },
  "secrets": {
    "vpn/{{ target.name }}.key": {
      "path": "/etc/wireguard/wg0.key", "mode": "0640", "owner": "root", "group": "systemd-network"
    }
  },
  "exports": {
    "address": { "type": "string", "value": "{{ settings.address }}", "doc": "Its address on the network." },
    "hub": { "type": "bool", "value": "{{ settings.hub }}", "doc": "Whether it relays." },
    "endpoint": { "type": "string", "optional": true, "value": "{{ settings.endpoint }}", "doc": "Where to dial it." },
    "public_key": { "type": "string", "optional": true, "value": "{{ settings.public_key }}", "doc": "Its public key." }
  }
}
```

`hosts/west/west.json` holds `"vpn": {"address": "10.0.0.1", "hub": true}`, and `hosts/west/west-prod.json` what belongs to west in production, `"vpn": {"endpoint": "203.0.113.157", "public_key": "AAAA…="}`.

`tasks/vpn/tree/etc/systemd/network/wg0.netdev.j2`:

```jinja
[NetDev]
Name=wg0
Kind=wireguard

[WireGuard]
PrivateKeyFile=/etc/wireguard/wg0.key
ListenPort={{ settings.port }}
{% for name, peer in exports.vpn | items %}
{% if name != target.name and peer.public_key is defined and (settings.hub or peer.hub) %}

[WireGuardPeer]
PublicKey={{ peer.public_key }}
AllowedIPs={{ peer.address }}/32
{% if peer.endpoint is defined %}
Endpoint={{ peer.endpoint }}:{{ settings.port }}
PersistentKeepalive=25
{% endif %}
{% endif %}
{% endfor %}
```

- carbon-prod, a spoke, gets west-prod's key, address and endpoint from west-prod's file; west-prod gets carbon-prod's key from carbon-prod's. Nobody copies a key, and carbon-lab sees only lab peers, with lab keys.
- The private key is a secret file an operator imports, its public half recorded in the target's file as above. The group `systemd-network` owns the key, so the task declares it from its package with a fixed id, the task's own choice ([`tasks.md`](tasks.md), Users).
