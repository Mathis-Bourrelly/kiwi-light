# Lighting Control Engine - KIWI-LIGHT
## Spécification technique et architecture du projet — v1.0

**Statut :** Architecture cible  
**Type :** Logiciel indépendant de contrôle lumière / LED pixel  
**Plateforme cible :** Windows 10/11 en priorité, linux  
**Usage cible :** Régies de tournois e-sport et événements live  
**Hardware initial :** 10 × LED bars SPI RGBW, 60 pixels/bar  
**Nombre total de pixels :** 600  
**Canaux RGBW :** 2400  
**Contrôleur initial :** AOSHOWLED PSAC4  
**Transport initial :** Art-Net → PSAC4 → SPI

---

# 1. Objectif du projet

Créer un logiciel indépendant permettant de piloter des installations LED pixel/RGBW en temps réel, avec :

- création d'effets paramétriques ;
- scènes et cues ;
- contrôle temps réel ;
- simulation virtuelle sans hardware ;
- sortie Art-Net ;
- support futur sACN et OSC ;
- génération d'effets par IA en langage naturel ;
- validation stricte des effets générés ;
- fonctionnement complet sans IA ni connexion Internet ;
- architecture suffisamment robuste pour une utilisation en régie.

Le logiciel ne doit pas dépendre de BlinderKitten.

BlinderKitten pourra éventuellement être utilisé comme système externe ou cible d'intégration, mais le moteur principal doit rester indépendant.

---

# 2. Principes fondamentaux

## 2.1 Le moteur lumière est la source de vérité

L'interface graphique ne calcule pas directement les valeurs DMX.

Elle demande au moteur :

```text
"Joue cette scène"
"Modifie la vitesse"
"Change la couleur"
"Active cet effet"
```

Le moteur produit ensuite les frames lumière.

---

## 2.2 L'IA ne contrôle jamais directement le hardware

Architecture obligatoire :

```text
Prompt utilisateur
       ↓
       IA
       ↓
Effect DSL / JSON
       ↓
Schema validation
       ↓
Safety validation
       ↓
Lighting Engine
       ↓
Frame RGBW
       ↓
Output
       ↓
Art-Net
       ↓
PSAC4
       ↓
SPI
       ↓
LED
```

L'IA ne doit jamais produire :

- du code exécutable ;
- des paquets Art-Net ;
- des commandes réseau arbitraires ;
- des accès directs au hardware.

---

## 2.3 Le logiciel doit fonctionner sans IA

L'IA est une fonctionnalité d'assistance.

Elle n'est jamais une dépendance du moteur.

Un show sauvegardé doit pouvoir être lancé avec :

```text
Internet = OFF
IA = OFF
```

---

## 2.4 Le rendu doit être déterministe

À configuration identique :

```text
Projet
+
Patch
+
Effet
+
Temps
+
Seed
```

doit toujours produire le même résultat.

Ceci est particulièrement important pour :

- les effets pseudo-aléatoires ;
- les tests ;
- les reproductions de bugs ;
- les sauvegardes ;
- les replays.

---

# 3. Architecture générale

```text
┌──────────────────────────────────────────────┐
│                 Tauri Desktop                │
│                                              │
│  ┌────────────────────────────────────────┐  │
│  │ React / TypeScript                     │  │
│  │                                        │  │
│  │ Dashboard                              │  │
│  │ Patch                                  │  │
│  │ Effects Editor                         │  │
│  │ Scene Editor                           │  │
│  │ Cue / Timeline                         │  │
│  │ Simulator                              │  │
│  │ AI Director                            │  │
│  └───────────────────┬────────────────────┘  │
│                      │ IPC                    │
│  ┌───────────────────▼────────────────────┐  │
│  │ Rust Control API                       │  │
│  └───────────────────┬────────────────────┘  │
│                      │                        │
│  ┌───────────────────▼────────────────────┐  │
│  │ Rust Lighting Engine                   │  │
│  │                                        │  │
│  │ Project Manager                        │  │
│  │ Patch Manager                          │  │
│  │ Effect Engine                          │  │
│  │ Scene Engine                           │  │
│  │ Timeline                               │  │
│  │ Renderer                               │  │
│  │ Safety                                 │  │
│  └───────────────────┬────────────────────┘  │
│                      │                        │
│  ┌───────────────────▼────────────────────┐  │
│  │ Output Worker                          │  │
│  │                                        │  │
│  │ Art-Net                                │  │
│  │ sACN                                   │  │
│  │ OSC                                    │  │
│  └───────────────────┬────────────────────┘  │
└──────────────────────┼───────────────────────┘
                       │
                    Ethernet
                       │
                       ▼
                    PSAC4
                       │
                       ▼
                   SPI / RGBW
                       │
                       ▼
                  10 LED Bars
```

---

# 4. Technologies

## 4.1 Backend / moteur

**Rust**

Version : dernière version stable supportée au début du projet.

Utilisation :

- moteur temps réel ;
- calcul des effets ;
- gestion des scènes ;
- patch ;
- conversion RGBW ;
- Art-Net ;
- sACN ;
- OSC ;
- validation ;
- sécurité ;
- persistence ;
- tests.

---

# 5. Frontend

## Technologie

- React
- TypeScript
- Vite
- Tauri 2

Le frontend ne doit jamais devenir responsable du timing critique du show.

---

# 6. Simulation

Le simulateur doit être utilisable sans hardware.

Mode initial :

```text
10 bars
×
60 pixels
=
600 pixels
```

Vue 2D obligatoire.

Vue 3D prévue.

Le simulateur doit afficher :

- couleur de chaque pixel ;
- intensité ;
- activité ;
- numéro de pixel ;
- numéro de barre ;
- FPS ;
- temps de rendu ;
- état du moteur ;
- état de la sortie.

---

# 7. Fréquence de rendu

Fréquence cible :

```text
60 FPS
```

Possibilité de sélectionner :

```text
30 FPS
40 FPS
50 FPS
60 FPS
```

La fréquence de rendu est indépendante de la fréquence d'envoi réseau lorsque cela est pertinent.

Le moteur doit utiliser une horloge monotone.

Il ne faut jamais utiliser l'heure système comme source principale du timing.

---

# 8. Modèle matériel

## 8.1 Rig

Configuration initiale :

```text
10 × LED Bar
60 pixels par bar
RGBW
```

Structure :

```text
Rig
 ├── Bar 01
 │    ├── Pixel 01
 │    ├── Pixel 02
 │    └── Pixel 60
 ├── Bar 02
 │    └── ...
 └── Bar 10
```

---

# 9. Pixel

Structure logique :

```json
{
  "r": 255,
  "g": 0,
  "b": 50,
  "w": 0
}
```

Toutes les valeurs :

```text
0 → 255
```

---

# 10. RGBW

Le moteur manipule toujours les pixels sous forme :

```text
R
G
B
W
```

Le mapping physique est réalisé uniquement dans la couche de sortie.

Ceci permet de supporter plus tard :

```text
RGB
RGBW
GRBW
WRGB
RGB+W
```

sans modifier les effets.

---

# 11. Patch

Le patch décrit le matériel physique.

Exemple :

```json
{
  "bars": 10,
  "pixels_per_bar": 60,
  "pixel_format": "RGBW",
  "color_order": "RGBW",
  "pixel_direction": "forward",
  "bar_order": "1-10"
}
```

Le patch doit également définir :

- univers ;
- adresse DMX ;
- interface réseau ;
- destination ;
- protocole ;
- mapping pixel ;
- inversion ;
- ordre des barres ;
- groupes.

---

# 12. Mapping univers

Un pixel RGBW utilise :

```text
4 channels
```

Un univers DMX contient :

```text
512 channels
```

Donc :

```text
512 / 4 = 128 pixels
```

Pour 600 pixels :

```text
600 / 128 = 4.6875
```

Il faut donc :

```text
5 univers
```

Configuration initiale :

```text
Universe 1 → pixels 000–127
Universe 2 → pixels 128–255
Universe 3 → pixels 256–383
Universe 4 → pixels 384–511
Universe 5 → pixels 512–599
```

---

# 13. Effect DSL

Les effets ne doivent pas être stockés comme des frames DMX.

Ils doivent être décrits de manière paramétrique.

Exemple :

```json
{
  "type": "wave",
  "target": "all_bars",
  "axis": "pixel",
  "direction": "left_to_right",
  "speed": 1.4,
  "width": 0.15,
  "tail": 0.35,
  "color": {
    "r": 0,
    "g": 80,
    "b": 255,
    "w": 20
  },
  "intensity": 1.0
}
```

Le moteur transforme cette définition en pixels.

---

# 14. Types d'effets initiaux

Le moteur doit prévoir une architecture extensible.

Effets de base :

```text
solid
gradient
pulse
fade
wave
chase
wipe
strobe
flash
rainbow
random
sparkle
breath
mirror
center_out
outside_in
alternate
```

---

# 15. Cibles

Un effet peut cibler :

```text
all
all_bars
bar
group
pixel
range
odd_bars
even_bars
center
left
right
```

Exemple :

```json
{
  "target": {
    "type": "group",
    "id": "odd_bars"
  }
}
```

---

# 16. Groupes

Le système doit permettre de créer des groupes :

```text
ALL
ODD
EVEN
LEFT
RIGHT
CENTER
PAIRS
BAR_01
BAR_02
...
```

Les groupes peuvent être personnalisés.

---

# 17. Modificateurs

Les effets peuvent recevoir plusieurs modificateurs.

Exemple :

```text
Wave
 +
Pulse
 +
Flash
 +
Color
```

Architecture :

```text
Base Effect
     ↓
Spatial Modifier
     ↓
Temporal Modifier
     ↓
Color Modifier
     ↓
Intensity Modifier
     ↓
Output
```

---

# 18. Paramètres standard

Tous les effets doivent utiliser autant que possible les mêmes conventions.

Paramètres possibles :

```text
speed
frequency
phase
width
size
intensity
opacity
attack
release
density
spread
direction
color
duration
BPM
```

Les plages doivent être définies dans le schema.

Exemple :

```text
intensity = 0.0 → 1.0
speed = -10.0 → +10.0
width = 0.0 → 1.0
```

---

# 19. Temps musical

Le moteur doit supporter :

```text
BPM
beat
bar
measure
phase
```

Exemple :

```json
{
  "sync": {
    "mode": "bpm",
    "bpm": 128,
    "division": "1/4"
  }
}
```

---

# 20. Random déterministe

Les effets aléatoires doivent utiliser une seed.

Exemple :

```json
{
  "random": {
    "seed": 123456
  }
}
```

La même seed doit produire le même résultat.

---

# 21. Scenes

Une scène est une combinaison d'effets.

Exemple :

```json
{
  "id": "match_start",
  "effects": [
    "blue_background",
    "center_wave",
    "white_flash"
  ]
}
```

---

# 22. Cues

Le système doit permettre une séquence :

```text
WAITING
   ↓
COUNTDOWN
   ↓
MATCH_START
   ↓
GAMEPLAY
   ↓
ROUND_WIN
   ↓
GAMEPLAY
   ↓
MATCH_WIN
```

Chaque cue peut définir :

- scène ;
- transition ;
- durée ;
- déclencheur ;
- BPM ;
- couleur ;
- intensité.

---

# 23. Transitions

Types initiaux :

```text
cut
fade
crossfade
wipe
flash
```

---

# 24. États de production

Le moteur possède trois états principaux.

```text
SIMULATION
ARMED
LIVE
```

### SIMULATION

Aucune sortie physique.

### ARMED

La sortie est configurée mais le système demande une activation explicite.

### LIVE

La sortie physique est active.

---

# 25. Sécurité

L'IA ne peut jamais activer LIVE.

Le passage :

```text
SIMULATION → LIVE
```

doit nécessiter une action explicite de l'utilisateur.

---

# 26. Blackout

Une commande d'urgence doit être disponible en permanence.

```text
BLACKOUT
```

Elle doit :

- couper immédiatement le rendu lumineux ;
- envoyer un état noir ;
- rester disponible même si l'interface est partiellement défaillante.

---

# 27. Watchdog

Le moteur doit surveiller :

```text
FPS
frame time
output latency
network errors
output status
engine heartbeat
```

Une perte de communication doit être détectée.

---

# 28. Séparation UI / moteur

Le moteur ne doit pas dépendre du thread graphique.

Architecture :

```text
UI
 │
 ├── commandes
 ▼
Control API
 │
 ▼
Engine
 │
 ▼
Output Worker
```

Si le frontend plante :

```text
Engine → continue
Output → continue
```

---

# 29. Output Worker

Le worker de sortie possède son propre cycle.

Il reçoit :

```text
Frame
```

et produit :

```text
Art-Net packets
```

Il ne doit jamais attendre le frontend.

---

# 30. Art-Net

Première sortie réseau à implémenter.

Le système doit gérer :

- univers ;
- adresse IP ;
- broadcast ;
- unicast ;
- interface réseau ;
- fréquence d'envoi ;
- priorité si nécessaire.

Le protocole doit être encapsulé dans :

```text
lighting-output
```

et ne doit pas être mélangé au moteur d'effets.

---

# 31. sACN

Support prévu après Art-Net.

Même abstraction :

```text
Lighting Frame
      ↓
Output Backend
      ├── Art-Net
      └── sACN
```

Le moteur ne doit pas savoir quel protocole est utilisé.

---

# 32. OSC

Support prévu pour :

- contrôle externe ;
- régie ;
- Stream Deck ;
- logiciels tiers ;
- automatisation.

---

# 33. API interne

Le frontend communique avec Rust avec des commandes structurées.

Exemples :

```text
load_project
save_project
start_scene
stop_scene
set_parameter
set_master
blackout
arm_live
disarm_live
get_status
get_patch
get_engine_state
```

---

# 34. Projet

Un projet doit être sauvegardé sous forme de fichier.

Extension recommandée :

```text
.lighting
```

Format interne :

```text
JSON versionné
```

Exemple :

```json
{
  "schema_version": 1,
  "project": {
    "name": "Tournament Arena"
  },
  "patch": {},
  "groups": [],
  "effects": [],
  "scenes": [],
  "cues": []
}
```

---

# 35. Versioning

Chaque projet possède :

```text
schema_version
```

Les futures versions du logiciel doivent pouvoir migrer les anciens projets.

---

# 36. Autosave

L'application doit sauvegarder automatiquement.

Principe :

```text
Projet principal
      +
Backup temporaire
      +
Historique
```

Une corruption d'un fichier ne doit pas détruire la seule copie du show.

---

# 37. AI Director

L'AI Director est une couche indépendante.

Entrée :

```text
langage naturel
```

Exemple :

```text
"Fais une vague rouge qui part du centre
avec un flash blanc toutes les 4 secondes."
```

Sortie :

```text
Effect DSL
```

---

# 38. AI Director — contraintes

L'IA doit connaître :

- nombre de barres ;
- nombre de pixels ;
- groupes ;
- couleurs ;
- effets disponibles ;
- paramètres autorisés ;
- limites de sécurité.

Elle doit recevoir un contexte de projet réduit au nécessaire.

---

# 39. Validation IA

Toute sortie IA passe par :

```text
JSON parser
 ↓
Schema validator
 ↓
Semantic validator
 ↓
Safety validator
 ↓
Effect compiler
```

Exemples d'erreurs :

```text
Unknown effect
Invalid parameter
Value out of range
Unknown group
Invalid color
Too many effects
Invalid duration
```

---

# 40. L'IA ne doit pas pouvoir inventer de nouveaux effets

Version initiale :

```text
AI
 ↓
choisit parmi les effets existants
 ↓
configure leurs paramètres
```

Elle ne peut pas demander :

```text
execute arbitrary code
```

Une future architecture de plugins pourra permettre des effets supplémentaires.

---

# 41. Cache IA

Les réponses validées doivent pouvoir être enregistrées.

Ainsi :

```text
Prompt
 ↓
AI
 ↓
Validated Effect
 ↓
Save
```

L'effet peut ensuite être réutilisé sans IA.

---

# 42. Fonctionnement offline

Toutes les fonctionnalités essentielles doivent fonctionner sans Internet :

```text
Patch
Effects
Scenes
Cues
Timeline
Simulation
Art-Net
sACN
OSC
```

L'IA peut être désactivée.

---

# 43. AI provider abstraction

L'application ne doit pas dépendre d'un fournisseur unique.

Architecture :

```text
AI Director
     │
     ├── OpenAI
     ├── Local model
     ├── Other provider
     └── Disabled
```

---

# 44. Simulator

Le simulateur reçoit exactement les mêmes frames que la sortie.

Important :

```text
Engine
  │
  ├── Simulator
  │
  └── Output
```

Le simulateur ne doit pas avoir son propre moteur d'effets.

Cela garantit :

```text
Ce que je vois
=
Ce que j'envoie
```

---

# 45. Mode debug

Le simulateur doit permettre d'inspecter :

```text
bar
pixel
RGBW
universe
DMX address
effect
layer
```

---

# 46. Monitoring

Dashboard temps réel :

```text
ENGINE
● RUNNING

FPS
60.0

FRAME TIME
2.1 ms

OUTPUT
● ACTIVE

ART-NET
5 universes

PACKETS
...

ERRORS
0
```

---

# 47. Logging

Logs structurés.

Niveaux :

```text
TRACE
DEBUG
INFO
WARN
ERROR
```

Un mode production doit limiter les logs coûteux.

---

# 48. Replay

Le moteur doit pouvoir enregistrer :

```text
commandes
scènes
cues
paramètres
timestamps
```

Cela permettra de reproduire un bug.

---

# 49. Tests

Le moteur doit être testé indépendamment de l'interface.

Tests obligatoires :

```text
Patch
RGBW conversion
Universe mapping
Effects
Timing
Scenes
Transitions
Random seeds
Art-Net packets
Safety validation
Project serialization
Project migration
```

---

# 50. Tests de rendu

Exemple :

```text
Wave
time = 0
seed = 123
parameters = X
```

doit produire une frame connue.

On pourra comparer :

```text
expected frame
vs
actual frame
```

---

# 51. Tests hardware

Avant connexion au PSAC4 :

```text
Engine
 ↓
Mock Art-Net receiver
```

Le mock doit vérifier :

- univers ;
- nombre de channels ;
- fréquence ;
- valeurs ;
- absence de corruption.

---

# 52. Preflight

Avant LIVE :

```text
PRE-FLIGHT
```

Vérifications :

```text
✓ Project valid
✓ Patch valid
✓ 10 bars detected
✓ 600 pixels
✓ RGBW
✓ 5 universes
✓ Output interface available
✓ IP valid
✓ No channel collision
✓ FPS valid
✓ No invalid effects
✓ No missing resources
```

Le LIVE doit être bloqué si une erreur critique est détectée.

---

# 53. Master intensity

Le moteur doit posséder un master global :

```text
0 → 100 %
```

Il intervient après le rendu des effets mais avant l'envoi.

```text
Effects
 ↓
Composition
 ↓
Master
 ↓
Output
```

---

# 54. Blackout vs Master

Le blackout est distinct du master.

```text
Master = 0 %
```

peut être modifié.

```text
BLACKOUT
```

est un état de sécurité.

---

# 55. Architecture des effets

Les effets doivent implémenter une interface commune.

Conceptuellement :

```text
Effect
 ├── prepare()
 ├── render()
 ├── reset()
 └── parameters()
```

Le moteur ne doit pas connaître les détails internes de chaque effet.

---

# 56. Composition

Plusieurs effets peuvent être superposés.

Exemple :

```text
Background
     +
Wave
     +
Sparkles
     +
Flash
```

Modes de composition prévus :

```text
replace
add
multiply
max
screen
overlay
```

La liste exacte sera validée pendant l'implémentation.

---

# 57. Color system

Le moteur utilise RGBW en sortie.

Pour les effets, il est possible de travailler avec :

```text
RGB
HSV
HSL
RGBW
```

Une couche de conversion centralisée doit éviter que chaque effet implémente sa propre conversion.

---

# 58. Position logique

Les pixels doivent pouvoir être représentés par une position normalisée :

```text
0.0 → 1.0
```

Exemple :

```text
Pixel 0 = 0.0
Pixel 59 = 1.0
```

Cela facilite les effets :

```text
wave
gradient
center_out
outside_in
```

---

# 59. Géométrie

Chaque barre possède :

```text
position
rotation
length
pixel_count
```

Cela permet au simulateur et aux futurs effets spatiaux de connaître la disposition physique.

---

# 60. Layout

Le système doit supporter plusieurs layouts.

Exemple :

```text
LINE
GRID
ARC
CUSTOM
```

Le layout ne doit pas être limité aux 10 barres initiales.

---

# 61. Groups dynamiques

Exemples :

```text
bars where index % 2 == 0
bars 1-5
center 4 bars
outer bars
```

Une syntaxe complète de sélection pourra être ajoutée ultérieurement.

---

# 62. Timeline

La timeline doit être indépendante des effets.

Elle contrôle :

```text
WHEN
```

Les effets contrôlent :

```text
WHAT
```

---

# 63. Séparation conceptuelle

```text
Timeline
   ↓
Scene
   ↓
Effect
   ↓
Renderer
```

Cette séparation permettra de réutiliser les effets dans plusieurs shows.

---

# 64. Bibliothèque d'effets

L'application doit posséder une bibliothèque :

```text
Basic
 ├── Solid
 ├── Fade
 ├── Pulse

Movement
 ├── Wave
 ├── Chase
 ├── Wipe

Energy
 ├── Strobe
 ├── Flash
 ├── Sparkle

Color
 ├── Rainbow
 ├── Gradient
 └── Color Chase
```

---

# 65. Presets

Les paramètres d'effets peuvent être sauvegardés comme presets.

Exemple :

```text
Blue Tournament Wave
Fast Red Chase
Victory Gold Pulse
Countdown Flash
```

---

# 66. Templates de scènes

Créer des templates :

```text
WAITING
COUNTDOWN
MATCH START
GAMEPLAY
ROUND WIN
ROUND LOSS
MATCH WIN
BREAK
```

Ces templates doivent rester modifiables.

---

# 67. Architecture logicielle Rust

Structure recommandée :

```text
lighting-control/
│
├── apps/
│   └── desktop/
│
├── crates/
│   ├── lighting-core/
│   ├── lighting-engine/
│   ├── lighting-effects/
│   ├── lighting-project/
│   ├── lighting-fixtures/
│   ├── lighting-output/
│   ├── lighting-artnet/
│   ├── lighting-sacn/
│   ├── lighting-osc/
│   ├── lighting-ai/
│   └── lighting-test/
│
├── frontend/
│   ├── components/
│   ├── pages/
│   ├── simulator/
│   ├── effects/
│   ├── scenes/
│   └── ai/
│
├── schemas/
│
├── examples/
│
├── tests/
│
└── docs/
```

---

# 68. lighting-core

Contient les structures fondamentales :

```text
Pixel
Frame
Color
Bar
Rig
Universe
Channel
Timestamp
```

Aucune dépendance UI.

---

# 69. lighting-engine

Contient :

```text
Engine
Scheduler
Effect runtime
Scene runtime
Cue runtime
Composition
Master
Safety
```

---

# 70. lighting-effects

Contient tous les effets.

Exemple :

```text
solid.rs
wave.rs
pulse.rs
chase.rs
strobe.rs
gradient.rs
sparkle.rs
```

---

# 71. lighting-project

Responsable de :

```text
load
save
serialize
deserialize
migration
validation
```

---

# 72. lighting-fixtures

Responsable du patch physique.

Contient :

```text
Fixture
Pixel mapping
Channel mapping
Universe mapping
Layout
Groups
```

---

# 73. lighting-output

Définit l'abstraction :

```text
OutputBackend
```

Implémentations :

```text
ArtNetOutput
SacnOutput
OscOutput
```

---

# 74. lighting-artnet

Uniquement le protocole Art-Net.

Il ne doit contenir aucune logique d'effet.

---

# 75. lighting-ai

Responsable de :

```text
prompt
AI provider
response parsing
schema validation
effect compilation
```

---

# 76. Desktop

Tauri sert uniquement de pont entre :

```text
React
```

et :

```text
Rust
```

Les commandes critiques sont traitées par Rust.

---

# 77. Frontend structure

```text
Dashboard
Patch
Simulator
Effects
Scenes
Timeline
AI Director
Settings
Diagnostics
```

---

# 78. Dashboard

Éléments principaux :

```text
LIVE / SIMULATION
MASTER
BLACKOUT
CURRENT SCENE
NEXT CUE
FPS
OUTPUT STATUS
NETWORK STATUS
```

---

# 79. Patch UI

Permet de modifier :

```text
bars
pixels
RGBW order
universe
IP
Art-Net
groups
layout
```

---

# 80. Effect Editor

Interface basée sur les paramètres.

Exemple :

```text
EFFECT
Wave

COLOR
████████

SPEED
──────●────

WIDTH
───●───────

TAIL
────●─────

DIRECTION
Left → Right
```

---

# 81. AI Director UI

Interface :

```text
┌─────────────────────────────┐
│ Décris ton effet...         │
│                             │
│ vague rouge + flash blanc   │
│                             │
│              [GENERATE]     │
└─────────────────────────────┘
```

L'utilisateur voit ensuite :

```text
Generated Effect

Wave
Speed: 1.4
Width: 0.15
Color: Red

Flash
Interval: 4s

[Preview]
[Apply]
[Cancel]
```

L'IA ne doit jamais appliquer automatiquement une modification importante au show LIVE.

---

# 82. Preview avant application

Toute génération IA doit pouvoir être prévisualisée.

Workflow :

```text
Prompt
 ↓
AI
 ↓
Validation
 ↓
Preview
 ↓
User approval
 ↓
Apply
```

---

# 83. Modification LIVE

En production, l'édition doit être séparée du show actif.

Concept :

```text
LIVE
 │
 └── Current Scene

EDITOR
 │
 └── Next Scene
```

Une modification peut être préparée sans modifier immédiatement le show actif.

---

# 84. Lock LIVE

Possibilité de verrouiller :

```text
LIVE SHOW
```

pour empêcher des modifications accidentelles.

---

# 85. Crash recovery

Au redémarrage :

```text
Recover previous project
Recover autosave
Recover last scene
```

Le logiciel ne doit jamais repasser automatiquement en LIVE.

---

# 86. Démarrage

État initial obligatoire :

```text
SIMULATION
```

Même si le dernier état était LIVE.

---

# 87. Réseau

Le logiciel doit permettre de sélectionner explicitement :

```text
Network Interface
```

Il ne faut pas supposer que la première interface Windows est la bonne.

---

# 88. Multi-output futur

Architecture prévue :

```text
Engine
 ├── Art-Net output 1
 ├── Art-Net output 2
 ├── sACN output
 └── simulator
```

---

# 89. Redondance future

Prévoir à terme :

```text
Primary Output
Secondary Output
```

avec possibilité de basculement.

Cette fonctionnalité n'est pas obligatoire pour le MVP.

---

# 90. Performance

Objectif initial :

```text
600 pixels RGBW
60 FPS
```

Le moteur doit avoir une marge importante.

L'objectif n'est pas simplement de réussir 600 pixels.

L'architecture doit pouvoir évoluer vers :

```text
5 000
10 000
50 000+
```

pixels sans réécriture fondamentale.

---

# 91. Allocation mémoire

La boucle de rendu temps réel doit éviter les allocations inutiles.

Préférer :

```text
buffers réutilisables
```

plutôt que :

```text
new frame
new pixels
new vectors
```

à chaque frame.

---

# 92. Threads

Architecture initiale :

```text
UI thread
Engine thread
Output thread
```

Les threads communiquent via des structures contrôlées.

---

# 93. Synchronisation

Le moteur doit éviter les locks longs dans la boucle temps réel.

Les modifications de scène peuvent être préparées puis appliquées à un point de synchronisation défini.

---

# 94. Command queue

Les commandes utilisateur passent par une queue :

```text
UI
 ↓
Command
 ↓
Command Queue
 ↓
Engine
```

Exemple :

```text
SetMaster(0.8)
StartScene("match_win")
SetEffectParameter(...)
Blackout
```

---

# 95. Priorités

Certaines commandes doivent avoir une priorité élevée.

Ordre conceptuel :

```text
Emergency / Blackout
      ↓
Safety
      ↓
Live control
      ↓
Scene control
      ↓
Editor
      ↓
AI
```

---

# 96. AI rate limiting

L'IA doit être limitée afin d'éviter :

```text
100 générations simultanées
```

Le système doit avoir :

```text
request timeout
retry limit
token limit
```

---

# 97. Validation de sécurité

Les limites globales doivent pouvoir être configurées :

```text
max intensity
max strobe frequency
max simultaneous effects
max FPS
max effect complexity
```

---

# 98. Strobe safety

Le système doit prévoir une limitation spécifique du strobe.

Exemple conceptuel :

```text
max_strobe_frequency
```

Le moteur doit refuser les valeurs supérieures aux limites configurées.

---

# 99. Production profile

Deux profils :

```text
DEVELOPMENT
PRODUCTION
```

Production peut verrouiller :

- paramètres dangereux ;
- configuration réseau ;
- accès IA ;
- modification LIVE.

---

# 100. Configuration

Les paramètres globaux doivent être séparés du projet.

```text
Application settings
     ≠
Show project
```

Exemple :

```text
Application:
- network interface
- UI preferences
- AI provider

Project:
- bars
- effects
- scenes
- cues
- patch
```

---

# 101. Hardware abstraction

Le moteur ne doit jamais supposer :

```text
PSAC4
```

Le PSAC4 appartient à la configuration/output.

Le même projet doit pouvoir fonctionner avec :

```text
PSAC4
Other Art-Net controller
sACN controller
Mock receiver
```

---

# 102. SPI abstraction

Le moteur ne doit pas connaître :

```text
WS2811
SK6812
UCS
```

Ces détails appartiennent au controller SPI.

Le projet décrit seulement :

```text
Pixel format
Color order
Mapping
```

---

# 103. Compatibilité future

Prévoir :

```text
RGB
RGBW
RGBA
RGBWW
```

si nécessaire.

---

# 104. Plugin system

Pas nécessaire pour le MVP.

Mais l'architecture des effets doit permettre plus tard :

```text
Built-in effects
        +
Plugin effects
```

Les plugins ne doivent pas pouvoir accéder librement au système.

---

# 105. BlinderKitten

BlinderKitten est totalement optionnel.

Le logiciel ne doit pas nécessiter son installation.

Une future intégration pourra utiliser :

```text
OSC
Art-Net
Export
```

selon les possibilités réellement disponibles dans la version utilisée.

---

# 106. Principe de licence

Ne pas intégrer directement du code provenant de projets GPL dans le moteur propriétaire sans analyse juridique préalable.

Une communication par protocole réseau peut permettre de garder les composants séparés, mais toute décision de licence devra être vérifiée avant distribution commerciale.

---

# 107. Documentation utilisateur

Le logiciel devra avoir :

```text
Getting Started
Patch
Effects
Scenes
Timeline
AI Director
Network
Production
Troubleshooting
```

---

# 108. Documentation développeur

Documentation :

```text
Architecture
Effect API
Output API
Project schema
AI schema
IPC API
Testing
Release process
```

---

# 109. CI/CD

Le projet doit utiliser une CI pour :

```text
cargo check
cargo test
cargo clippy
frontend build
schema validation
integration tests
```

---

# 110. Qualité Rust

Le code doit respecter :

```text
cargo fmt
cargo clippy
cargo test
```

Les warnings importants doivent être traités.

---

# 111. Gestion des erreurs

Pas de :

```text
unwrap()
```

dans les chemins critiques de production sauf cas explicitement justifié.

Les erreurs doivent être propagées avec des types d'erreur structurés.

---

# 112. Observabilité

Chaque session LIVE doit pouvoir fournir :

```text
session id
start time
project
patch
output
errors
warnings
```

---

# 113. Show file

Exemple de structure :

```text
tournament.lighting
```

Contient :

```text
project
patch
layout
groups
effects
scenes
cues
presets
metadata
```

---

# 114. Compatibilité

Le logiciel doit afficher clairement :

```text
Project schema: 1
Application supports: 1
```

Si le projet est incompatible :

```text
READ ONLY
```

plutôt que de risquer de le corrompre.

---

# 115. Roadmap

## Phase 1 — Core

Créer :

```text
Rust workspace
Pixel
Frame
Rig
Patch
Project
```

Objectif :

```text
10 × 60 RGBW
```

fonctionnel sans UI.

---

## Phase 2 — Effect engine

Implémenter :

```text
solid
fade
pulse
wave
chase
gradient
strobe
flash
sparkle
```

---

## Phase 3 — Simulator

Créer :

```text
React
Tauri
2D simulator
```

Le simulateur doit afficher les frames du moteur Rust.

---

## Phase 4 — Scenes

Ajouter :

```text
Scenes
Cues
Transitions
Timeline
Presets
```

---

## Phase 5 — Art-Net

Ajouter :

```text
Art-Net
5 univers
Mock receiver
Preflight
```

Puis connecter le PSAC4.

---

## Phase 6 — Production safety

Ajouter :

```text
SIMULATION
ARMED
LIVE
BLACKOUT
Watchdog
Monitoring
Autosave
Recovery
Logs
```

---

## Phase 7 — AI Director

Ajouter :

```text
Natural language
Effect DSL
Schema
Validation
Preview
Apply
Provider abstraction
```

---

## Phase 8 — Advanced control

Prévoir :

```text
OSC
MIDI
Stream Deck
Hotkeys
External triggers
```

---

## Phase 9 — Advanced simulator

Ajouter :

```text
3D
physical positions
camera
room
multiple fixtures
```

---

# 116. MVP réellement recommandé

Le premier prototype fonctionnel ne doit PAS commencer par l'IA.

Il doit être :

```text
Rust engine
     ↓
10 × 60 RGBW
     ↓
Wave / Pulse / Chase
     ↓
Simulator
```

Puis :

```text
Simulator
     ↓
Art-Net
     ↓
Mock receiver
```

Puis seulement :

```text
AI
```

---

# 117. Critère de réussite MVP

Le MVP est considéré fonctionnel lorsqu'il est possible de :

1. créer un projet ;
2. configurer 10 bars × 60 pixels RGBW ;
3. lancer un effet ;
4. voir les 600 pixels dans le simulateur ;
5. modifier les paramètres en temps réel ;
6. créer une scène ;
7. créer une transition ;
8. envoyer les 5 univers Art-Net ;
9. vérifier les paquets avec un mock receiver ;
10. sauvegarder le projet ;
11. recharger le projet ;
12. reproduire exactement le même effet.

---

# 118. Critère de réussite production

Avant utilisation réelle :

```text
✓ Aucun crash observé sur tests longue durée
✓ Engine indépendant de l'UI
✓ Blackout fonctionnel
✓ Watchdog fonctionnel
✓ Preflight fonctionnel
✓ Autosave
✓ Recovery
✓ Logs
✓ Art-Net testé
✓ Hardware testé
✓ Simulation = sortie réelle
✓ IA désactivable
✓ Fonctionnement offline
✓ Projets versionnés
```

---

# 119. Philosophie générale

Le logiciel doit suivre cette hiérarchie :

```text
STABILITÉ
    ↓
PRÉVISIBILITÉ
    ↓
PERFORMANCE
    ↓
FLEXIBILITÉ
    ↓
IA
```

L'IA est une interface intelligente vers le système.

Elle n'est pas le système.

---

# 120. Architecture finale

```text
                         USER
                           │
                           ▼
                  ┌────────────────┐
                  │ React / Tauri  │
                  │ UI             │
                  └───────┬────────┘
                          │
              ┌───────────┴───────────┐
              │                       │
              ▼                       ▼
        AI Director              Manual Control
              │                       │
              └───────────┬───────────┘
                          │
                     Commands / DSL
                          │
                          ▼
                ┌────────────────────┐
                │ VALIDATION LAYER   │
                └─────────┬──────────┘
                          │
                          ▼
                ┌────────────────────┐
                │  RUST LIGHT ENGINE │
                │                    │
                │ Effects            │
                │ Scenes             │
                │ Timeline           │
                │ Scheduler          │
                │ Composition        │
                │ Patch              │
                │ Safety             │
                └─────────┬──────────┘
                          │
                       RGBW Frame
                          │
              ┌───────────┴───────────┐
              │                       │
              ▼                       ▼
        ┌───────────┐           ┌────────────┐
        │ Simulator │           │Output      │
        │ WebGL     │           │Worker Rust │
        └───────────┘           └─────┬──────┘
                                      │
                              ┌───────┴────────┐
                              │                │
                           Art-Net           sACN
                              │
                              ▼
                           PSAC4
                              │
                              ▼
                         SPI / RGBW
                              │
                              ▼
                       10 × LED BAR
                       600 PIXELS
```

---

# 121. Décision technique finale

Le projet sera développé autour de :

**Rust**
pour le moteur temps réel et toutes les fonctions critiques.

**Tauri 2**
pour l'application desktop.

**React + TypeScript**
pour l'interface.

**WebGL / Three.js**
pour la simulation.

**JSON versionné**
pour les projets et le DSL d'effets.

**Art-Net**
comme première sortie hardware.

**sACN / OSC**
comme sorties futures.

**IA**
comme couche indépendante de génération et d'assistance.

**BlinderKitten**
comme intégration éventuelle et non comme dépendance.

---

# 122. Règle absolue

Aucune fonctionnalité d'interface, d'IA, de simulation ou de réseau ne doit pouvoir compromettre directement la boucle temps réel du moteur.

Le chemin critique doit rester :

```text
Clock
 ↓
Scheduler
 ↓
Effects
 ↓
Renderer
 ↓
Output Worker
 ↓
Art-Net
```

Le reste est périphérique.

Cette séparation constitue la base de la stabilité du logiciel en environnement de régie.