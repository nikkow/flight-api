# Premiers pas

FlightDeck Link lit votre vol dans le simulateur et le transmet à vos propres applications : un écran mural, un script, une
installation domotique. Cette page vous mène d'un premier essai, sans écrire de code, à un petit programme bien à vous.

## Comment ça marche

1. FlightDeck Link tourne sur le PC du simulateur et suit le vol.
2. Votre application, sur le même PC ou sur un autre appareil de votre réseau, lui pose une question : « où en est le vol ? »
3. FlightDeck Link répond par un court texte, facile à lire pour un programme, dans un format appelé JSON.

Cette façon de poser des questions à un programme s'appelle une API. La vôtre se trouve à une **adresse**, affichée dans la
fenêtre de FlightDeck Link, par exemple `http://192.168.1.50:47800`. La première partie, `192.168.1.50`, désigne votre PC sur
le réseau. La seconde, `47800`, est le **port** : la porte du PC à laquelle FlightDeck Link répond.

Dans tous les exemples, remplacez `192.168.1.50:47800` par l'adresse affichée dans votre fenêtre.

## Essayer dans le navigateur

Un navigateur ne sait pas envoyer le jeton, le mot de passe qui protège votre vol. Le temps de cet essai, désactivez-le :

1. Dans FlightDeck Link, ouvrez les réglages (l'engrenage), décochez « Demander un jeton », puis cliquez sur « Enregistrer ».
2. Dans un navigateur, ouvrez l'adresse de votre fenêtre suivie de `/v1/flight` : `http://192.168.1.50:47800/v1/flight`

Si aucun vol n'est en cours, vous lisez `{"flight":null}` : tout fonctionne, il n'y a simplement rien à raconter pour
l'instant. Chargez un vol dans le simulateur, puis rechargez la page : l'avion, sa position et son altitude apparaissent.

Une fois l'essai terminé, cochez de nouveau « Demander un jeton », puis « Enregistrer ».

## Demander avec le jeton

Le jeton est une longue suite de lettres et de chiffres, créée par FlightDeck Link. Votre application l'envoie avec chaque
question, pour prouver qu'elle a le droit de lire le vol. Pour obtenir le vôtre, ouvrez les réglages (l'engrenage) et cliquez sur « Copier le
jeton ».

Windows possède un outil pour poser des questions au clavier, `curl.exe`. Ouvrez PowerShell depuis le menu Démarrer et tapez
ceci sur une seule ligne, avec votre adresse, et votre jeton à la place de `VOTRE_JETON` :

```
curl.exe -H "Authorization: Bearer VOTRE_JETON" http://192.168.1.50:47800/v1/flight
```

Vous obtenez la même réponse que dans le navigateur. Sur Mac ou Linux, écrivez `curl` au lieu de `curl.exe`.

## Votre premier programme

Celui-ci est en [Python](https://www.python.org/) et n'a besoin de rien d'autre. Enregistrez-le sous le nom `flight.py`, avec
votre adresse et votre jeton en haut. Ouvrez ensuite PowerShell dans le dossier de ce fichier et lancez `python flight.py` :

```python
import json
import urllib.request

ADDRESS = "http://192.168.1.50:47800"
TOKEN = "VOTRE_JETON"

question = urllib.request.Request(
    ADDRESS + "/v1/flight",
    headers={"Authorization": "Bearer " + TOKEN},
)
with urllib.request.urlopen(question) as answer:
    flight = json.load(answer)["flight"]

if flight is None:
    print("Aucun vol pour le moment")
else:
    print("Phase :", flight["phase"])
    print("Altitude :", flight["position"]["altitude_ft"], "pieds")
```

Tout autre langage capable d'ouvrir une adresse web convient. Seule exception, le code d'une page web : les navigateurs ne le
laissent pas lire l'API. Faites poser la question par un programme à vous, qui donnera la réponse à la page.

## Si cela ne marche pas

| Ce que vous voyez | Ce qu'il faut faire |
|---|---|
| Aucune réponse, depuis un autre appareil | Vérifiez qu'il est sur le même réseau que le PC, et que le pare-feu de Windows autorise FlightDeck Link sur les réseaux privés. |
| Aucune réponse, même sur le PC | Vérifiez que FlightDeck Link est ouvert, et que l'adresse est bien celle de sa fenêtre. |
| `bad_token` | Le jeton manque ou est faux. Copiez-le de nouveau depuis les réglages. |
| `bad_host` | Utilisez l'adresse affichée dans la fenêtre, avec ses chiffres. |
| `{"flight":null}` | Aucun vol en cours. Chargez-en un dans le simulateur, et vérifiez que la fenêtre l'affiche. |
