toast-file-dialog-failed = Impossible d'ouvrir la boîte de dialogue
toast-background-image-failed = Impossible d'afficher cette image en arrière-plan

# trouble
trouble-retry = Réessayer
toast-settings-broken = Corrigez la ligne { $name } de settings.toml pour enregistrer les modifications
toast-tray-unavailable = Il n'y a pas de zone de notification où placer l'icône
toast-link-copied = Lien copié
toast-keybind-taken = { $name } n'a plus ce raccourci
toast-teto-jellyfin-saved = Réglages Jellyfin enregistrés. La détection est à jour.
toast-teto-validate-ok = Connecté en tant que { $name }.
toast-teto-validate-failed = La vérification a échoué.
toast-detection-save-failed = La correction n'a pas pu être enregistrée.
toast-teto-secret-saved = Enregistré, chiffré.
toast-teto-disconnected = Déconnecté.
toast-teto-secret-kept = Rien de saisi : la valeur enregistrée est gardée.
toast-teto-signin-opened = Terminez la connexion dans votre navigateur.
toast-teto-signin-failed = La connexion a échoué.
toast-site-saved = { $name } enregistré
toast-site-removed = { $name } retiré
toast-site-save-failed = Vos sites de suivi n'ont pas pu être enregistrés.
toast-theme-delete-failed = Impossible de supprimer { $name }
toast-example-copied = Exemple copié
toast-settings-save-failed = Les paramètres n'ont pas pu être enregistrés
toast-settings-overwritten = settings.toml a changé sur le disque, votre dernière modification n'a donc pas été enregistrée

toast-sample-plain = L'événement a été créé
toast-sample-done = Enregistré dans votre bibliothèque
toast-sample-info = Arrivez 10 minutes avant l'événement.
toast-sample-warning = Votre session se termine dans cinq minutes
toast-sample-failed = Le serveur est injoignable
toast-sample-loading = Envoi de votre liste
toast-sample-event = Événement créé
toast-sample-event-detail = Dimanche 3 décembre à 9 h 00
toast-sample-delete = { $name } supprimé
toast-sample-undo = Annuler
toast-sample-cancel = Annuler
toast-sample-undone = Annulé
toast-sample-queued = { $name } ajouté à votre liste
toast-sample-long = Ce toast en dit bien plus que les autres, donc le texte doit passer sur une deuxième, voire une troisième ligne sans pousser le bouton de fermeture hors de la carte
toast-sample-saving = Enregistrement de { $name }
toast-sample-saved = { $name } enregistré
toast-sample-save-failed = { $name } n'a pas pu être enregistré
toast-sample-save-failed-detail = Le serveur a répondu 503 Service Unavailable
toast-sample-lasting = Celui-ci reste affiché jusqu'à ce que vous le fermiez
toast-sample-burst = Toast numéro { $name }
toast-watchlist-failed = Votre liste n'a pas pu être modifiée
toast-watchlist-added = { $name } a été ajouté à votre liste
toast-watchlist-added-unknown = { $name } a été ajouté tel quel : l'anime n'a pas été reconnu. Donnez-lui un identifiant pour l'envoyer à vos services
toast-watchlist-completed = { $name } était déjà dans votre liste : ce que vous avez saisi y a été ajouté
toast-watchlist-known = { $name } était déjà dans votre liste. Rien ne change
toast-removal-done = { $name } a été retiré
toast-removal-stopped = { $name } n'a pas été retiré
toast-watchlist-exported = { $count ->
    [one] { $count } anime exporté
   *[other] { $count } animes exportés
}
toast-sync-running = Lecture de votre liste { $name }
toast-sync-done = { $count ->
    [one] Listes synchronisées, { $count } anime modifié
   *[other] Listes synchronisées, { $count } animes modifiés
}
toast-sync-ahead = { $count ->
    [one] { $count } anime peut être envoyé vers vos services
   *[other] { $count } animes peuvent être envoyés vers vos services
}
toast-upload-done = { $count ->
    [0] Vos services avaient déjà tout
    [one] { $count } anime envoyé
   *[other] { $count } animes envoyés
}
toast-upload-troubled = { $count ->
    [one] { $count } anime n'a pas été envoyé
   *[other] { $count } animes n'ont pas été envoyés
}
toast-upload-stopped = { $name } n'a pas été envoyé
toast-secrets-locked = Le trousseau du bureau ne s'est pas ouvert : les comptes enregistrés ne peuvent pas être lus. Déverrouillez-le, puis relancez Teto.
toast-token-ends = Votre jeton d'accès { $name } expire bientôt. Créez-en un nouveau, puis collez-le dans Paramètres, onglet Services.
toast-upload-sign-in = Reconnectez-vous à { $name } pour continuer à envoyer ce que vous regardez
toast-upload-paused = Les envois vers { $name } sont en pause
toast-upload-accounts = Ouvrir les comptes
toast-sync-same = Votre liste est à jour
toast-sync-troubled = La synchronisation n'est pas allée au bout
toast-sync-nothing = Connectez un service de suivi pour synchroniser votre liste
toast-resume-failed = Impossible d'ouvrir l'épisode là où vous l'aviez laissé
toast-watchlist-lost = Votre liste est introuvable : une liste vide a été créée. Synchronisez pour la remplir depuis vos services.
toast-sync-details = Détails
toast-mpv-added = La ligne a été ajoutée. Redémarrez mpv pour l'utiliser
toast-mpv-on = mpv est déjà configuré. Redémarrez-le s'il était ouvert
toast-mpv-set = La configuration de mpv contient déjà cette option, désactivée ou pour un seul profil. Elle a été laissée telle quelle
toast-mpv-failed = La configuration de mpv n'a pas pu être lue ou modifiée
toast-players-saved = Lecteurs vidéo enregistrés

# discord
toast-discord-application-saved = Application ID enregistré
toast-discord-application-removed = Application ID retiré. Le statut passe par l'application de Teto
