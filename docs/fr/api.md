# L'API, version 1

Voici la liste complète de ce que votre application peut demander, et de ce qu'elle reçoit. Si vous n'avez jamais utilisé
d'API, commencez par les [premiers pas](start.md).

Il existe quatre adresses, à ajouter à celle affichée dans la fenêtre :

| Adresse | Ce qu'elle donne |
|---|---|
| `/v1/flight` | le vol à cet instant : position, phase, avion, aéroports, temps restant |
| `/v1/flight/track` | le trajet parcouru et le reste du plan de vol, pour les dessiner sur une carte |
| `/v1/events` | les deux mêmes, envoyés à mesure qu'ils changent |
| `/v1/messages` | fait entendre un message audio dans le cockpit |

Pour afficher le vol de temps en temps, demandez `/v1/flight`. Pour le suivre en direct, utilisez `/v1/events`.

Rien ici ne peut agir sur le simulateur : le vol est seulement lu, et un message seulement entendu.

## Accès

Envoyez le jeton des [réglages](settings.md) avec chaque requête, dans un en-tête nommé `Authorization`. Une requête est une
question posée à l'API ; un en-tête est une ligne d'information qui l'accompagne, à côté de son adresse :

```
Authorization: Bearer VOTRE_JETON
```

Le jeton ne se met jamais dans l'adresse elle-même : il y serait refusé.

- **Les pages web** ne peuvent pas appeler l'API. Les navigateurs ne le permettent que si le programme l'accepte (par des
  en-têtes CORS), et FlightDeck Link ne l'accepte pas, afin qu'un site que vous visitez ne puisse pas lire votre vol.
- **Sans jeton**, quand « Demander un jeton » est désactivé dans les réglages, appelez l'API par son adresse IP
  (`192.168.1.50`), par un nom sans point (`mon-pc`), ou par un nom qui finit par `.local`, `.lan`, `.home`, `.internal` ou
  `.home.arpa`. Tout autre nom est refusé.
- **Restez chez vous.** Les échanges ne sont pas chiffrés, et quelqu'un sur votre réseau pourrait lire le jeton. N'ouvrez jamais
  le port sur votre box pour atteindre l'API depuis Internet.

## Le vol en cours

```
curl.exe -H "Authorization: Bearer VOTRE_JETON" http://192.168.1.50:47800/v1/flight
```

```json
{
  "flight": {
    "id": "20261231-125035",
    "phase": "climb",
    "paused": false,
    "started_at": "2026-12-31T12:50:35Z",
    "departed_at": "2026-12-31T12:51:15Z",
    "position": {
      "lat": 48.99359,
      "lon": 2.514674,
      "altitude_ft": 2144,
      "ground_speed_kt": 192,
      "heading_deg": 264.6
    },
    "aircraft": "Boeing 787-10",
    "aircraft_type": "B78X",
    "airline": "AIRFRANCE",
    "flight_number": "1252",
    "departure": { "ident": "LFPG", "name": "Charles de Gaulle", "lat": 49.009722, "lon": 2.547778 },
    "destination": { "ident": "EGLL", "name": "London Heathrow", "lat": 51.4775, "lon": -0.461389 },
    "distance_left_nm": 172.5,
    "remaining_s": 2110
  }
}
```

Hors d'un vol, la réponse est `{"flight": null}`. Ce n'est pas une erreur : il n'y a simplement aucun vol à raconter.

| Champ | Contenu |
|---|---|
| `id` | le nom de ce vol : quand il change, un autre vol a commencé |
| `phase` | voir plus bas |
| `paused` | le simulateur est en pause |
| `started_at` | quand l'avion a été chargé, en temps universel (UTC) |
| `departed_at` | quand il a bougé pour la première fois, en temps universel, ou `null` avant cela |
| `position` | latitude et longitude en degrés, altitude en pieds, vitesse par rapport au sol en nœuds, et cap en degrés depuis le nord vrai (et non magnétique) |
| `aircraft` | le nom du type d'avion, ou de sa livrée quand le type est inconnu, ou `null` |
| `aircraft_type` | le code court du type utilisé en aviation (OACI), comme `B78X`, ou `null` s'il est inconnu |
| `airline`, `flight_number` | la compagnie et le numéro de vol, tels que l'avion les indique, ou `null` |
| `departure`, `destination` | selon le plan de vol chargé dans le simulateur, ou `null` ; `name` vaut `null` pour un aéroport inconnu |
| `distance_left_nm` | milles nautiques restants le long de la route, 0 une fois posé à destination, ou `null` |
| `remaining_s` | estimation des secondes restantes, ou `null` ; si vous accélérez le temps dans le simulateur, elle en tient compte |

`null` signifie « inconnu ». Votre application doit s'y attendre : sans plan de vol, par exemple, `destination` vaut `null`.

Pour afficher une heure d'arrivée, ajoutez `remaining_s` à l'heure de votre propre appareil. L'horloge du simulateur peut
indiquer une tout autre heure.

La `phase` est l'une de celles-ci :

| Phase | Signification |
|---|---|
| `gate` | avion chargé, qui n'a pas encore bougé |
| `taxi` | au sol, avant le décollage ou après l'atterrissage |
| `climb`, `cruise`, `descent` | en vol : montée, croisière, descente |
| `arrived` | posé, puis frein de parking serré ou moteurs coupés depuis 30 s |
| `interrupted` | retour au menu, ou simulateur fermé |

Une fois le vol arrivé ou interrompu, vous le recevez encore pendant 5 minutes. Ensuite, la réponse est `null`.

## Le trajet

```
curl.exe -H "Authorization: Bearer VOTRE_JETON" http://192.168.1.50:47800/v1/flight/track
```

```json
{
  "id": "20261231-125035",
  "track": [[48.998458, 2.604232], [48.998392, 2.603166]],
  "ahead": [[49.785278, 2.368611], [51.4775, -0.461389]]
}
```

Chaque point est une paire, la latitude puis la longitude. Reliez les points pour tracer une ligne sur une carte.

- `track` est le trajet déjà parcouru, du premier mouvement à maintenant.
- `ahead` est le reste du plan de vol, jusqu'à la destination. Il est vide sans plan de vol, ou après l'atterrissage.

Hors d'un vol, la réponse est l'erreur `no_flight`, avec le code 404.

## Événements

Avec les deux adresses précédentes, votre application doit reposer la question à chaque fois. Ici, elle la pose une seule fois,
la connexion reste ouverte, et FlightDeck Link envoie les nouvelles à mesure. Essayez : les lignes défilent jusqu'à ce que vous
appuyiez sur Ctrl+C.

```
curl.exe -N -H "Authorization: Bearer VOTRE_JETON" http://192.168.1.50:47800/v1/events
```

Chaque nouvelle est un événement : une ligne avec son nom, une ligne avec ses données, puis une ligne vide.

```
event: point
data: {"id":"20261231-125035","point":[48.998392,2.603166]}
```

Ce format s'appelle [server-sent events](https://developer.mozilla.org/fr/docs/Web/API/Server-sent_events). Beaucoup de langages
ont une bibliothèque pour le lire. En Python, ceci suffit :

```python
import json
import urllib.request

ADDRESS = "http://192.168.1.50:47800"
TOKEN = "VOTRE_JETON"

question = urllib.request.Request(
    ADDRESS + "/v1/events",
    headers={"Authorization": "Bearer " + TOKEN},
)
with urllib.request.urlopen(question, timeout=15) as news:
    for line in news:
        name, _, value = line.decode().strip().partition(": ")
        if name == "event":
            event = value
        elif name == "data" and event == "flight":
            flight = json.loads(value)["flight"]
            print(flight["phase"] if flight else "Aucun vol")
```

Il existe cinq événements :

| Événement | Ce qu'il contient | Ce qu'il faut en faire |
|---|---|---|
| `flight` | la même chose que `/v1/flight` | remplacer le vol affiché |
| `track` | la même chose que `/v1/flight/track` | remplacer tout le trajet affiché |
| `point` | un nouveau point du trajet | l'ajouter à la fin de `track` |
| `messages` | la même chose que `/v1/messages` | montrer si un message peut être envoyé |
| `message` | comment un [message audio](#messages-audio) s'est terminé | le dire à la personne qui l'a envoyé |

Vous recevez l'état complet à la connexion. En vol, les nouvelles arrivent ensuite toutes les secondes, ou au rythme choisi dans
les réglages. Le reste du temps, `flight` arrive au moins toutes les 5 secondes, même si rien ne change, pour montrer que la
connexion est vivante.

Trois règles rendent une application fiable :

- Si rien n'arrive pendant 15 secondes, la connexion est perdue : ouvrez-en une autre. L'exemple ci-dessus s'arrête alors avec
  une erreur.
- Après une coupure, ne cherchez pas ce que vous avez manqué : la nouvelle connexion recommence par l'état complet.
- Quand `flight` vaut `null`, effacez aussi le trajet.

Changer le jeton, le port ou le rythme dans les réglages ferme aussi la connexion.

## Messages audio

Votre application peut se faire entendre dans le cockpit : elle envoie un court enregistrement, et FlightDeck Link le fait entendre sur le
PC après un bip. C'est désactivé au départ : activez-le dans les [réglages](settings.md#messages), où se choisissent aussi le
bip, la sortie audio et le volume.

```
curl.exe -H "Authorization: Bearer VOTRE_JETON" --data-binary "@message.mp3" http://192.168.1.50:47800/v1/messages
```

```json
{ "id": "m-20270101-143205-1" }
```

Ce que vous envoyez est un fichier MP3, ou un fichier WAV (PCM, 16 bits), quel que soit son nom :

- mono ou stéréo, de 8 à 48 kHz ; la stéréo est jouée en mono ;
- 30 secondes et 3 Mo au plus ;
- envoyé en 10 secondes au plus, avec sa taille dans un en-tête `Content-Length`. `curl` et la plupart des bibliothèques
  l'ajoutent d'eux-mêmes.

La réponse porte le code 202, et arrive quand le message commence. Un message refusé n'est pas gardé pour plus tard :
renvoyez-le s'il a encore un intérêt.

Pour savoir d'avance si un message serait accepté, interrogez la même adresse sans rien envoyer :

```json
{ "ready": false, "reason": "no_flight" }
```

`reason` vaut `null` quand `ready` vaut `true`. Sinon, c'est `messages_off`, `no_flight`, `no_output` ou `busy`, expliqués avec
les [erreurs](#erreurs). L'événement `messages` annonce chaque changement.

Quand le message se termine, l'événement `message` dit comment :

```
event: message
data: {"id":"m-20270101-143205-1","reason":null,"status":"played"}
```

`status` vaut `played` (entendu) ou `failed` (échoué). En cas d'échec, `reason` vaut `no_output` si la sortie a été débranchée
entre-temps, ou `stopped` si le message a été arrêté depuis le PC. Réécouter un message depuis la fenêtre n'envoie aucun
événement.

Rien n'est écrit sur le disque. Le dernier message reste en mémoire, pour être réécouté, jusqu'au suivant, à la fin du vol ou à
la fermeture du programme.

## Erreurs

Quand quelque chose ne va pas, la réponse porte un code de 400 ou plus, et dit pourquoi : `{"error": "bad_token"}`.

| Code | Erreur | Ce qu'elle signifie |
|---|---|---|
| 400 | `bad_request` | la requête n'est pas écrite comme le veut HTTP, ou le message est incomplet |
| 401 | `bad_token` | le jeton manque ou est faux : copiez-le de nouveau depuis les réglages |
| 403 | `bad_host` | sans jeton, l'API doit être appelée par son adresse IP ou un nom local : voir [Accès](#accès) |
| 403 | `messages_off` | les messages audio sont désactivés dans les réglages |
| 404 | `no_flight` | il n'y a pas de trajet à donner hors d'un vol |
| 404 | `not_found` | cette adresse n'existe pas : vérifiez son orthographe |
| 405 | `bad_method` | cette adresse ne répond qu'aux requêtes GET, et POST pour `/v1/messages` |
| 408 | `too_slow` | le message a mis plus de 10 secondes à arriver |
| 409 | `no_flight` | les messages ne sont entendus que pendant un vol |
| 409 | `busy` | un message est déjà en cours |
| 411 | `no_length` | l'en-tête `Content-Length` manque |
| 413 | `message_too_long` | le message dépasse 30 secondes ou 3 Mo |
| 415 | `bad_audio` | le message n'est ni un MP3 ni un WAV du [type attendu](#messages-audio) |
| 431 | `too_long` | les en-têtes de la requête sont trop longs |
| 503 | `no_output` | la sortie choisie pour les messages est débranchée |
| 503 | `too_many_clients` | 8 connexions sont déjà ouvertes : fermez-en une |

## Évolutions

La version 1 peut recevoir de nouveaux champs, de nouveaux événements et de nouvelles phases. Écrivez votre application pour
qu'elle ignore ceux qu'elle ne connaît pas, et elle continuera de fonctionner. Un changement qui pourrait la casser aurait une
nouvelle adresse, commençant par `/v2`.

## Sans le simulateur

Vous pouvez rejouer un vol enregistré pour travailler sur votre application, sur n'importe quel ordinateur. Il vous faut le code
source de FlightDeck Link et [Rust](https://www.rust-lang.org/tools/install), le langage dans lequel il est écrit. Dans le
dossier du code source, sur Mac ou Linux :

```
FLIGHTDECK_TOKEN=test cargo run --example replay -- vol-20261231-110312.csv 10
```

Dans PowerShell, sous Windows :

```
$env:FLIGHTDECK_TOKEN="test"; cargo run --example replay -- vol-20261231-110312.csv 10
```

Le jeton est alors `test`, et `10` rejoue le vol dix fois plus vite. Les messages audio y sont acceptés, mais pas entendus.
