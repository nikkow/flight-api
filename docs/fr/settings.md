# Réglages

Cliquez sur l'engrenage dans la fenêtre de FlightDeck Link. Vos choix sont retenus quand vous cliquez sur « Enregistrer », et
s'appliquent aussitôt : il n'y a rien à relancer. Les messages audio ont leur propre onglet, [Messages](#messages). Tout le
reste est sous « Général ».

Vous pouvez tout laisser tel quel. Voici les choix faits pour vous au départ :

| Réglage | Au départ |
|---|---|
| Demander un jeton | activé |
| Port | 47800 |
| Envoi du vol | toutes les secondes |
| Enregistrer les vols | activé, à côté du programme |
| Vérifier au démarrage | activé |
| Recevoir aussi les préversions | désactivé |
| Langue | celle de Windows |
| Activer les messages audio | désactivé |

## Accès

**Demander un jeton.** Le jeton est un mot de passe pour vos applications : celles qui ne l'envoient pas n'obtiennent aucune
réponse. Laissez ce réglage activé, sauf si vous faites confiance à tous les appareils de votre réseau. S'il est désactivé,
n'importe lequel peut lire votre vol.

FlightDeck Link crée le jeton lui-même, et n'en montre que le début :

- l'œil l'affiche en entier ;
- « Copier le jeton » le copie, prêt à être collé dans votre application ;
- la flèche ronde le remplace, par exemple si quelqu'un l'a vu. Vos applications ne reçoivent alors plus le vol, jusqu'à ce que
  vous leur donniez le nouveau.

## Réseau

**Port.** Un PC fait tourner beaucoup de programmes qui répondent sur le réseau. Le port est le numéro qui les distingue, et la
fin de l'adresse affichée dans la fenêtre. Ne le changez que si la fenêtre indique qu'il est déjà pris : choisissez un autre
nombre, jusqu'à 65535, par exemple 47801. Indiquez ensuite la nouvelle adresse à vos applications.

**Envoi du vol.** Certaines applications restent connectées et reçoivent le vol au fur et à mesure, au lieu de reposer sans
cesse la question. Ce réglage est le temps entre deux envois : 1, 2, 5 ou 10 secondes. Une seconde donne le mouvement le plus
fluide sur une carte. Choisissez plus pour un appareil lent. Une nouvelle phase du vol, comme le début de la descente, est
toujours envoyée aussitôt.

Quand vous changez le jeton, le port ou ce rythme, les applications connectées sont coupées et doivent se reconnecter.

## Enregistrements

**Enregistrer les vols.** FlightDeck Link écrit tout ce qu'il lit, une fois par seconde, dans un fichier nommé
`vol-<date>.csv`. Vous pouvez l'ouvrir dans un tableur comme Excel, par exemple pour tracer l'altitude d'un vol. Un même fichier
sert de l'ouverture du programme à sa fermeture.

Dans la fenêtre, le symbole du dossier ouvre leur emplacement. « Parcourir » en choisit un autre. Quand vous en changez, un nouveau fichier y commence.

Si le disque est plein ou débranché, l'enregistrement s'arrête, mais vos applications reçoivent toujours le vol.

## Mises à jour

**Vérifier au démarrage.** FlightDeck Link demande à GitHub, le site où il est publié, s'il existe une version plus récente. Si
c'est le cas, un lien apparaît dans la fenêtre. Rien n'est téléchargé ni installé sans vous. « Vérifier » pose la question tout
de suite.

**Recevoir aussi les préversions.** Les préversions sont des versions encore à l'essai. Vous profitez plus tôt des nouveautés,
mais elles peuvent être instables : pour un vol important, préférez une version stable.

## Langue

La fenêtre existe en français, en anglais et en allemand. Au départ, elle suit la langue de Windows, ou s'affiche en anglais si
Windows est dans une autre langue. Ce que reçoivent vos applications ne change pas avec la langue.

## Messages

**Activer les messages audio.** Vos applications peuvent envoyer un court message audio, entendu sur ce PC. Il ne s'entend que
pendant un vol : le reste du temps, ou quand ce choix est désactivé, les messages sont refusés. Le jeton
est nécessaire : sans lui, n'importe qui sur votre réseau pourrait se faire entendre dans votre cockpit. Si vous désactivez le jeton, les
messages le sont aussi.

**Bip.** Ce qui s'entend juste avant un message : rien, un son, deux, ou une courte mélodie. Le bouton à côté fait écouter le bip
sur la sortie et au volume choisis plus bas.

**Sortie audio.** Le casque ou les haut-parleurs où s'entendent les messages. Au départ, c'est la sortie que Windows utilise. Si
celle que vous avez choisie est débranchée, elle s'affiche en orange et les messages sont refusés jusqu'à son retour : ils ne
sont jamais joués ailleurs.

**Volume.** Celui du bip et des messages uniquement. Les enregistrements faibles ou forts sont d'abord ramenés à peu près au même
niveau.

Dans la fenêtre principale, une ligne indique si un message est en cours. Vous pouvez l'y arrêter, puis réécouter le dernier
jusqu'à la fin du vol.

## Si les réglages sont illisibles

FlightDeck Link vous le dit à l'ouverture. Les réglages se trouvent dans ce fichier :

```
%LOCALAPPDATA%\flightdeck-link\settings.json
```

Collez cette ligne dans la barre d'adresse de l'Explorateur de fichiers pour le trouver. Supprimez le fichier, puis rouvrez
FlightDeck Link : tous les réglages reviennent à leur valeur de départ, avec un nouveau jeton à copier dans vos applications.
