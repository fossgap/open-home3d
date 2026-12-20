// The labels travel with the exported file. No preferences, text from the
// home or network requests are needed to change the viewer language.
const languages=['en','fr','de','es'];
const labels={
  language:['Language','Langue','Sprache','Idioma'],
  floor:['Floor','Étage','Etage','Planta'],
  camera:['Saved viewpoints','Points de vue enregistrés','Gespeicherte Blickwinkel','Puntos de vista guardados'],
  saved:['Saved views','Vues enregistrées','Gespeicherte Ansichten','Vistas guardadas'],
  view:['View','Vue','Ansicht','Vista'],
  orbit:['Orbit','Orbite','Orbit','Órbita'],
  walk:['Walk','Visite','Gehen','Paseo'],
  reset:['Reset','Départ','Zurück','Inicio'],
  restart:['Reset the current view','Rétablir la vue de départ','Ansicht zurücksetzen','Restablecer la vista actual'],
  enter:['Enter VR','Entrer en VR','VR starten','Entrar en RV'],
  exit:['Exit VR','Quitter la VR','VR beenden','Salir de RV'],
  startVR:[
    'Enter virtual reality from the current walking position',
    'Passer en réalité virtuelle depuis la position de visite actuelle',
    'Virtuelle Realität an der aktuellen Position starten',
    'Entrar en realidad virtual desde tu posición actual'
  ],
  info:['About this view and language','Aide et langue','Hilfe und Sprache','Ayuda e idioma'],
  close:['Close','Fermer','Schließen','Cerrar'],
  dismiss:['Dismiss message','Masquer le message','Meldung schließen','Cerrar mensaje'],
  out:['Zoom out','Zoom arrière','Verkleinern','Alejar'],
  in:['Zoom in','Zoom avant','Vergrößern','Acercar'],
  left:['Step left','Pas à gauche','Schritt nach links','Paso a la izquierda'],
  forward:['Walk forward','Avancer','Vorwärts','Avanzar'],
  back:['Walk back','Reculer','Rückwärts','Retroceder'],
  right:['Step right','Pas à droite','Schritt nach rechts','Paso a la derecha'],
  map:[
    'Floor plan. Click a clear spot to move there.',
    'Plan. Cliquez sur un espace libre pour vous y rendre.',
    'Grundriss. Klicken Sie auf eine freie Stelle, um dorthin zu gehen.',
    'Plano. Haz clic en un espacio libre para ir allí.'
  ],
  model:[
    'Interactive home model. Move with W A S D or the arrow keys. Turn with J and L. Look up or down with I and K.',
    'Modèle interactif. Déplacez-vous avec Z Q S D ou les flèches. Tournez avec J et L. Levez ou baissez les yeux avec I et K.',
    'Interaktives Haus. Mit W A S D oder den Pfeiltasten bewegen. Mit J und L drehen. Mit I und K nach oben oder unten schauen.',
    'Modelo interactivo. Muévete con W A S D o las flechas. Gira con J y L. Mira arriba o abajo con I y K.'
  ],
  intro:[
    'This read-only copy works offline. Drag to turn. In Walk, use the arrows or W A S D to move. Click an open space on the plan to jump there.',
    'Cette copie en lecture seule fonctionne hors ligne. Faites glisser la vue pour tourner. En mode Visite, déplacez-vous avec les flèches ou Z Q S D. Cliquez sur un espace libre du plan pour vous y rendre.',
    'Diese schreibgeschützte Kopie funktioniert offline. Ziehen Sie die Ansicht, um sich zu drehen. Im Modus Gehen bewegen Sie sich mit den Pfeiltasten oder W A S D. Ein Klick auf eine freie Stelle im Grundriss bringt Sie dorthin.',
    'Esta copia de solo lectura funciona sin conexión. Arrastra para girar. En Paseo, muévete con las flechas o W A S D. Haz clic en un espacio libre del plano para ir allí.'
  ],
  keyboard:[
    'Use J and L to turn, I and K to look up or down. Escape returns to Orbit.',
    'Tournez avec J et L. Regardez en haut ou en bas avec I et K. Échap revient en mode Orbite.',
    'Drehen Sie sich mit J und L. Mit I und K schauen Sie nach oben oder unten. Esc kehrt in den Orbit zurück.',
    'Gira con J y L. Mira arriba o abajo con I y K. Pulsa Esc para volver a Órbita.'
  ],
  stairsName:['Stairs','Escalier','Treppe','Escalera'],
  stairs:[
    'Walk along the stairs to change floors, or use the floor menu to jump to a landing.',
    'Prenez l’escalier pour changer d’étage ou choisissez un palier dans le menu des étages.',
    'Wechseln Sie die Etage über die Treppe oder wählen Sie im Etagenmenü einen Treppenabsatz.',
    'Sube o baja las escaleras para cambiar de planta o elige una planta en el menú para ir al rellano.'
  ],
  headset:[
    'Choose a starting point in Walk, then press Enter VR. Use the left stick to walk and the right stick to turn. A trigger press takes a short step. Use your headset’s exit control to return.',
    'Choisissez le point de départ en mode Visite, puis sélectionnez Entrer en VR. Utilisez le manche gauche pour marcher et le droit pour tourner. Appuyez sur la gâchette pour faire un pas. Quittez la VR depuis le casque pour revenir.',
    'Wählen Sie unter Gehen einen Startpunkt und dann VR starten. Mit dem linken Stick gehen Sie, mit dem rechten drehen Sie sich. Die Auslösetaste bewegt Sie einen Schritt vorwärts. Beenden Sie VR am Headset, um zurückzukehren.',
    'Elige un punto de partida en Paseo y pulsa Entrar en RV. Usa la palanca izquierda para caminar y la derecha para girar. Pulsa el gatillo para dar un paso. Para volver, usa el control de salida del visor.'
  ],
  opening:['Opening the model…','Ouverture du modèle…','Modell wird geöffnet…','Abriendo el modelo…'],
  cannot:['Cannot open the tour.','Impossible d’ouvrir la visite.','Rundgang kann nicht geöffnet werden.','No se puede abrir el recorrido.'],
  orbitHint:[
    'Drag to orbit   ·   Scroll to zoom   ·   Choose Walk to go inside',
    'Glissez pour tourner   ·   Molette pour zoomer   ·   Visite pour entrer',
    'Ziehen zum Drehen   ·   Scrollen zum Zoomen   ·   Mit Gehen eintreten',
    'Arrastra para girar   ·   Usa la rueda para acercar   ·   Elige Paseo para entrar'
  ],
  walkHint:[
    'Drag to look around   ·   W A S D to move   ·   Click the plan to jump',
    'Glissez pour regarder   ·   Z Q S D pour marcher   ·   Cliquez sur le plan pour vous déplacer',
    'Ziehen zum Umsehen   ·   W A S D zum Gehen   ·   Ziel im Grundriss anklicken',
    'Arrastra para mirar   ·   W A S D para caminar   ·   Haz clic en un punto del plano'
  ],
  shotHint:[
    'Drag to look around   ·   Scroll to zoom   ·   Choose Orbit to return',
    'Glissez pour regarder   ·   Molette pour zoomer   ·   Orbite pour revenir',
    'Ziehen zum Umsehen   ·   Scrollen zum Zoomen   ·   Mit Orbit zurückkehren',
    'Arrastra para mirar   ·   Usa la rueda para acercar   ·   Vuelve con Órbita'
  ],
  restoring:['Restoring the 3D view…','Restauration de la vue 3D…','3D-Ansicht wird wiederhergestellt…','Restaurando la vista 3D…'],
  restoreFailed:[
    'Could not restore 3D graphics. Reopen this file to try again.',
    'Impossible de restaurer la vue 3D. Rouvrez ce fichier pour réessayer.',
    'Die 3D-Ansicht konnte nicht wiederhergestellt werden. Öffnen Sie die Datei erneut.',
    'No se pudo restaurar la vista 3D. Vuelve a abrir el archivo para intentarlo de nuevo.'
  ],
  exitHelp:[
    'Use the headset controls to exit VR.',
    'Utilisez les commandes du casque pour quitter la VR.',
    'Beenden Sie VR über die Steuerung des Headsets.',
    'Usa los controles del visor para salir de RV.'
  ],
  vrFailed:[
    'VR could not start. Check your headset and browser permissions. You can still explore in Walk.',
    'La VR n’a pas démarré. Vérifiez le casque et les autorisations du navigateur. Vous pouvez continuer en mode Visite.',
    'VR konnte nicht gestartet werden. Prüfen Sie Headset und Browserberechtigungen. Der Modus Gehen ist weiterhin verfügbar.',
    'No se pudo iniciar la RV. Comprueba el visor y los permisos del navegador. Puedes continuar en Paseo.'
  ],
  stopped:[
    'VR rendering stopped. Return to Walk to continue exploring.',
    'L’affichage VR s’est arrêté. Revenez en mode Visite pour continuer.',
    'VR-Anzeige gestoppt. Wechseln Sie zurück zu Gehen.',
    'Se ha detenido la vista de RV. Vuelve a Paseo para continuar.'
  ]
};

const languageMenu=byId('language');
let lang=(navigator.languages||[navigator.language]).map(s=>languages.indexOf(s.toLowerCase().split('-')[0])).find(i=>i>=0)??0;
const text=id=>labels[id][lang];

function updateFloorText(){
  const index=shotMenu.value;
  shotMenu.replaceChildren(new Option(text('saved'),''));
  meta.shots.forEach((s,i)=>shotMenu.add(new Option(text('view')+' '+(i+1),String(i))));
  shotMenu.value=index;
  const area=meta.area.toFixed(2).replace('.',lang?',':'.');
  byId('sub').textContent=(floorMenu.hidden?meta.level+'   ·   ':'')+area+' m²';
}
function updateHint(){
  hint.textContent=text(shot?'shotHint':walking?'walkHint':'orbitHint');
}
function translate(){
  const code=languages[lang];
  document.documentElement.lang=code;
  languageMenu.value=code;
  for(const node of document.querySelectorAll('[data-text]'))node.textContent=text(node.dataset.text);
  for(const node of document.querySelectorAll('[data-label]'))node.setAttribute('aria-label',text(node.dataset.label));
  byId('vr').title=text(immersive?'exitHelp':'startVR');
  byId('vr').textContent=text(immersive?'exit':'enter');
  byId('reset').title=text('restart');
  if(!drawing){hint.textContent=text('opening');return}
  updateFloorText();
  updateHint();
}
languageMenu.onchange=()=>{
  lang=languages.indexOf(languageMenu.value);
  translate();
  interactive();
};
