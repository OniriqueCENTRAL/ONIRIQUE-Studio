<div align="center">

<img alt="" src="crates/os-app/assets/lemonstudio.png" width="128">

# ONIRIQUE Studio

Un logiciel de musique pour Windows, gratuit et à code ouvert, qui ouvre vos projets FL Studio.

**[Télécharger](https://onirique.store/studio)** · [Signaler un problème](https://onirique.store/support)

<img alt="ONIRIQUE Studio : un morceau dans la playlist, avec le rack d'instruments" src="docs/assets/screenshot.webp" width="900">

</div>

> **ONIRIQUE Studio is a modified version of [Lemon Studio](https://github.com/ItsAlphaNeon/Lemon-Studio)** by ItsAlphaNeon
> and its contributors, changed by ONIRIQUE since December 26, 2026. It is a separate project: please don't report its
> problems to Lemon Studio. Same licence, GPL-3.0-or-later.

## D'où il vient

ONIRIQUE Studio est une version modifiée de [Lemon Studio](https://github.com/ItsAlphaNeon/Lemon-Studio), le logiciel libre
d'ItsAlphaNeon et de ses contributeurs. Le moteur, le mixeur, la lecture des projets et les effets intégrés viennent d'eux :
merci à eux. L'historique complet de leur travail est conservé dans ce dépôt.

## Ce qu'ONIRIQUE a changé

- L'interface « Nuit & Braise » et quatre thèmes : Minuit, Rêve lucide, Éclipse et Aube.
- Une deuxième interface, Lune : une piste par ligne avec ses commandes, la tranche de la piste choisie à gauche, et une
  console complète. On en change dans OPTIONS ▸ Réglages du thème, sans toucher au projet ni au son.
- Les projets s'enregistrent en `.onir`. Les `.lemon` et les `.flp` s'ouvrent toujours, et l'original n'est jamais modifié.
- Projets FL Studio : retard des plugins compensé même quand il est annoncé tard, projets aux canaux incomplets, sortie
  invalide d'un plugin coupée au lieu de tout faire taire.
- LEVELER : égalise les voix des pistes choisies, mot par mot, et montre sur le clip ce qu'il a changé.
- Chaque interface a ses thèmes, son navigateur, ses réglages et ses raccourcis : ceux de FL Studio dans Studio, ceux de
  LUNA dans Lune (la liste est dans AIDE ▸ Raccourcis clavier, et dans Help pour Lune).
- Lune reprend les repères de LUNA : ses menus, ses barres de travail (REC, MIDI, EDIT, MIX), l'ordre de sa console, sa
  colonne d'écoute et ses gestes de souris.
- Dans Lune : une bande par piste et une console de sommation par bus, versions de piste, gel, groupes de tranches, retours
  casque, silences retirés, export clip par clip, pré-roll, correction des enceintes depuis un fichier de filtres.
- Dans Studio, raccourcis clavier de FL Studio, valeur affichée quand on tourne un potard, souris plus réactive.
- Jusqu'à 64 effets par piste de mixeur.
- ARA 2 pour les plugins VST3 (Melodyne, VocAlign...) : menu d'un clip audio, « Modifier avec ARA ».
- Playlist de Studio : zoom jusqu'à l'échantillon, Ctrl + clic gauche pour la zone à boucler, aimantation de FL Studio.
- Import depuis FL Studio : modèles, préréglages de mixeur, thèmes, dossiers et projets récents, et n'importe quel `.fst` (tranche
  de mixeur, effet, instrument). Export d'un projet en `.flp` pour FL Studio.
- Sessions de LUNA, exportées en AAF par LUNA.
- Interface en français ou en anglais (Réglages ▸ Général ▸ Langue).
- Pour la voix : piste prête en un clic, assemblage des prises d'un enregistrement en boucle, paroles qui défilent.
- Mesure LUFS, morceau de référence au même volume, tempo et tonalité d'une prod glissée, export d'une sortie (master,
  instru, a cappella, pistes) en une fois.
- La version de onirique.store demande un compte ONIRIQUE gratuit et peut envoyer un master dans ONIRIQUE CLOUD. Une
  version compilée depuis ce code n'en demande pas.
- Une page « Stream » pour garder [ONIRIQUE STREAM](https://onirique.store/boutique) actif dans tous les projets.
- Un installeur et des mises à jour signées, publiés sur onirique.store.

Les plugins ONIRIQUE et ONIRIQUE Session sont des programmes séparés, qui ne font pas partie de ce dépôt.

<table>
  <tr>
    <td width="50%"><img alt="Le mixeur" src="docs/assets/screenshot-mixer.webp"></td>
    <td width="50%"><img alt="Le piano roll" src="docs/assets/screenshot-piano-roll.webp"></td>
  </tr>
  <tr>
    <td width="50%"><img alt="Lune : les pistes" src="docs/assets/screenshot-lune.webp"></td>
    <td width="50%"><img alt="Lune : la console" src="docs/assets/screenshot-lune-console.webp"></td>
  </tr>
</table>

## Compiler

Il faut [Rust](https://rustup.rs/) (stable, 1.89 ou plus récent), les outils C++ de Visual Studio et libclang.

```bash
git clone https://github.com/OniriqueCENTRAL/ONIRIQUE-Studio.git
cd ONIRIQUE-Studio
cargo run -p lemonstudio --release
```

Une copie compilée soi-même ne se met pas à jour toute seule. L'installeur et les mises à jour de Windows se fabriquent avec
[tools/package/publier.sh](tools/package/publier.sh). Les documents de [docs/](docs) sont ceux de Lemon Studio.

## Licence

[GPL-3.0-or-later](LICENSE), comme Lemon Studio. Les licences des bibliothèques et des polices utilisées sont dans
[THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).

FL Studio est une marque d'Image-Line, VST de Steinberg, ARA et Melodyne de Celemony, VocAlign de Synchro Arts, LUNA d'Universal
Audio. ONIRIQUE Studio n'est lié à aucun d'eux.
