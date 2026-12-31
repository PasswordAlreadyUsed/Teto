toast-file-dialog-failed = No se pudo abrir el diálogo de archivos
toast-background-image-failed = No se pudo mostrar esa imagen como fondo

# trouble
trouble-retry = Reintentar
toast-settings-broken = Corrige la línea { $name } de settings.toml para guardar los cambios
toast-tray-unavailable = No hay ninguna bandeja del sistema donde poner el icono
toast-link-copied = Enlace copiado
toast-keybind-taken = { $name } ya no tiene ese atajo
toast-teto-jellyfin-saved = Ajustes de Jellyfin guardados. Detección actualizada.
toast-teto-validate-ok = Conectado como { $name }.
toast-teto-validate-failed = La comprobación falló.
toast-detection-save-failed = No se pudo guardar la corrección.
toast-teto-secret-saved = Guardado en la bóveda.
toast-teto-disconnected = Desconectado.
toast-teto-secret-kept = No se escribió nada: se mantiene el valor guardado.
toast-teto-signin-opened = Termina de iniciar sesión en tu navegador.
toast-teto-signin-failed = Falló el inicio de sesión.
toast-site-saved = { $name } guardado
toast-site-removed = { $name } quitado
toast-site-save-failed = No se pudieron guardar tus sitios de seguimiento.
toast-theme-delete-failed = No se puede eliminar { $name }
toast-example-copied = Ejemplo copiado
toast-settings-save-failed = No se pudieron guardar los ajustes
toast-settings-overwritten = settings.toml cambió en el disco, así que tu último cambio no se guardó

toast-sample-plain = Se creó el evento
toast-sample-done = Guardado en tu biblioteca
toast-sample-info = Llega 10 minutos antes del evento.
toast-sample-warning = Tu sesión termina en cinco minutos
toast-sample-failed = No se pudo conectar con el servidor
toast-sample-loading = Subiendo tu lista
toast-sample-event = Evento creado
toast-sample-event-detail = Domingo, 3 de diciembre, a las 9:00
toast-sample-delete = Se eliminó { $name }
toast-sample-undo = Deshacer
toast-sample-cancel = Cancelar
toast-sample-undone = Deshecho
toast-sample-queued = { $name } añadido a tu lista
toast-sample-long = Este aviso dice bastante más que los demás, así que el texto tiene que pasar a una segunda y quizá a una tercera línea sin sacar el botón de cerrar de la tarjeta
toast-sample-saving = Guardando { $name }
toast-sample-saved = Se guardó { $name }
toast-sample-save-failed = No se pudo guardar { $name }
toast-sample-save-failed-detail = El servidor respondió 503 Service Unavailable
toast-sample-lasting = Este se queda hasta que lo cierres
toast-sample-burst = Aviso número { $name }
toast-watchlist-failed = No se pudo cambiar tu lista
toast-watchlist-added = { $name } se añadió a tu lista
toast-watchlist-added-unknown = { $name } se añadió tal como lo escribiste: el anime no se reconoció. Dale un ID para enviarlo a tus servicios
toast-watchlist-completed = { $name } ya estaba en tu lista: lo que escribiste se añadió a ella
toast-watchlist-known = { $name } ya estaba en tu lista. No cambió nada
toast-removal-done = { $name } se quitó
toast-removal-stopped = { $name } no se quitó
toast-watchlist-exported = { $count ->
    [one] { $count } anime exportado
   *[other] { $count } animes exportados
}
toast-sync-running = Leyendo tu lista de { $name }
toast-sync-done = { $count ->
    [one] Listas sincronizadas, { $count } anime cambiado
   *[other] Listas sincronizadas, { $count } animes cambiados
}
toast-sync-ahead = { $count ->
    [one] { $count } anime se puede enviar a tus servicios
   *[other] { $count } animes se pueden enviar a tus servicios
}
toast-upload-done = { $count ->
    [0] Tus servicios ya tenían todo
    [one] { $count } anime enviado
   *[other] { $count } animes enviados
}
toast-upload-troubled = { $count ->
    [one] { $count } anime no se envió
   *[other] { $count } animes no se enviaron
}
toast-upload-stopped = No se envió { $name }
toast-secrets-locked = El llavero de tu escritorio no se abrió, así que las cuentas guardadas no se pueden leer. Desbloquéalo y vuelve a iniciar Teto.
toast-token-ends = Tu token de acceso de { $name } caduca pronto. Crea uno nuevo y pégalo en Ajustes, en Servicios.
toast-upload-sign-in = Vuelve a iniciar sesión en { $name } para seguir enviando lo que ves
toast-upload-paused = El envío a { $name } está en pausa
toast-upload-accounts = Abrir cuentas
toast-sync-same = Tu lista está al día
toast-sync-troubled = La sincronización no llegó hasta el final
toast-sync-nothing = Conecta un servicio de seguimiento para sincronizar tu lista
toast-resume-failed = No se pudo abrir el episodio donde lo dejaste
toast-watchlist-lost = No se encontró tu lista, así que se creó una vacía. Sincroniza para volver a llenarla desde tus servicios.
toast-sync-details = Detalles
toast-mpv-added = Se añadió la línea. Reinicia mpv para usarla
toast-mpv-on = mpv ya está configurado. Reinícialo si estaba abierto
toast-mpv-set = La configuración de mpv ya tiene esta opción, desactivada o solo para un perfil. Se dejó como estaba
toast-mpv-failed = No se pudo leer o cambiar la configuración de mpv
toast-players-saved = Reproductores multimedia guardados

# discord
toast-discord-application-saved = ID de aplicación guardado
toast-discord-application-removed = ID de aplicación quitado. El estado se muestra con la aplicación de Teto
