toast-file-dialog-failed = 파일 대화 상자를 열 수 없습니다.
toast-background-image-failed = 해당 이미지를 배경으로 표시하지 못했습니다.

# trouble
trouble-retry = 다시 시도
toast-settings-broken = 변경 사항을 저장하려면 settings.toml의 { $name }번째 줄을 수정하세요.
toast-tray-unavailable = 아이콘을 표시할 시스템 트레이가 없습니다.
toast-link-copied = 링크가 복사되었습니다.
toast-keybind-taken = { $name }에서 해당 단축키가 해제되었습니다.
toast-teto-jellyfin-saved = Jellyfin 설정을 저장했습니다. 감지가 업데이트되었습니다.
toast-teto-validate-ok = { $name }(으)로 연결되었습니다.
toast-teto-validate-failed = 확인에 실패했습니다.
toast-detection-save-failed = 수정 내용을 저장할 수 없습니다.
toast-teto-secret-saved = 보관소에 저장되었습니다.
toast-teto-disconnected = 연결이 해제되었습니다.
toast-teto-secret-kept = 입력된 내용이 없어 저장된 값을 유지합니다.
toast-teto-signin-opened = 브라우저에서 로그인을 마치세요.
toast-teto-signin-failed = 로그인에 실패했습니다.
toast-site-saved = { $name } 저장됨
toast-site-removed = { $name } 삭제됨
toast-site-save-failed = 추적 사이트를 저장할 수 없습니다.
toast-theme-delete-failed = { $name }을(를) 삭제할 수 없습니다.
toast-example-copied = 예시를 복사했습니다
toast-settings-save-failed = 설정을 저장하지 못했습니다.
toast-settings-overwritten = 디스크에서 settings.toml이 변경되어 마지막 변경 사항이 저장되지 않았습니다.

toast-sample-plain = 이벤트가 생성되었습니다.
toast-sample-done = 라이브러리에 저장되었습니다.
toast-sample-info = 이벤트 시작 10분 전에 도착해 주세요.
toast-sample-warning = 세션이 5분 후에 종료됩니다.
toast-sample-failed = 서버에 연결할 수 없습니다.
toast-sample-loading = 목록 업로드 중
toast-sample-event = 이벤트 생성됨
toast-sample-event-detail = 12월 3일 일요일 오전 9:00
toast-sample-delete = { $name } 삭제됨
toast-sample-undo = 실행 취소
toast-sample-cancel = 취소
toast-sample-undone = 실행 취소됨
toast-sample-queued = { $name }이(가) 목록에 추가되었습니다
toast-sample-long = 이 알림 메시지는 다른 메시지보다 훨씬 길기 때문에 닫기 버튼을 카드 밖으로 밀어내지 않고 두 번째 줄과 세 번째 줄로 자연스럽게 줄바꿈되어야 합니다.
toast-sample-saving = { $name } 저장 중
toast-sample-saved = { $name } 저장됨
toast-sample-save-failed = { $name }을(를) 저장하지 못했습니다.
toast-sample-save-failed-detail = 서버에서 503 Service Unavailable 응답을 보냈습니다.
toast-sample-lasting = 이 알림은 직접 닫을 때까지 유지됩니다.
toast-sample-burst = 알림 번호 { $name }
toast-watchlist-failed = 내 목록을 변경할 수 없습니다
toast-watchlist-added = { $name }이(가) 내 목록에 추가되었습니다
toast-watchlist-added-unknown = { $name }을(를) 입력한 대로 추가했습니다. 작품을 인식하지 못했습니다. 서비스로 보내려면 ID를 입력하세요
toast-watchlist-completed = { $name }은(는) 이미 내 목록에 있습니다. 입력한 내용이 여기에 추가되었습니다
toast-watchlist-known = { $name }은(는) 이미 내 목록에 있습니다. 변경된 것은 없습니다
toast-removal-done = { $name }이(가) 삭제되었습니다
toast-removal-stopped = { $name }이(가) 삭제되지 않았습니다
toast-watchlist-exported = { $count ->
       *[other] 작품 { $count }개를 내보냈습니다
}
toast-sync-running = { $name } 목록을 읽는 중
toast-sync-done = { $count ->
       *[other] 목록을 동기화했습니다. 작품 { $count }개가 변경되었습니다
}
toast-sync-ahead = { $count ->
       *[other] 작품 { $count }개를 서비스로 보낼 수 있습니다
}
toast-upload-done = { $count ->
        [0] 서비스에 이미 모두 있습니다
       *[other] 작품 { $count }개를 보냈습니다
}
toast-upload-troubled = { $count ->
       *[other] 작품 { $count }개를 보내지 못했습니다
}
toast-upload-stopped = { $name }에 보내지 못했습니다
toast-secrets-locked = 데스크톱의 키 체인을 열 수 없어 저장된 계정을 읽을 수 없습니다. 잠금을 해제한 다음 teto를 다시 시작하세요.
toast-token-ends = { $name } 액세스 토큰이 곧 만료됩니다. 새 토큰을 만든 다음 설정의 서비스에 붙여 넣으세요.
toast-upload-sign-in = 시청 내용을 계속 보내려면 { $name }에 다시 로그인하세요
toast-upload-paused = { $name }(으)로의 전송이 일시 정지되었습니다
toast-upload-accounts = 계정 열기
toast-sync-same = 내 목록이 최신입니다
toast-sync-troubled = 동기화가 끝까지 완료되지 않았습니다
toast-sync-nothing = 목록을 동기화하려면 추적 서비스를 연결하세요
toast-resume-failed = 시청하던 위치에서 에피소드를 열 수 없습니다
toast-watchlist-lost = 내 목록을 찾을 수 없어 빈 목록을 만들었습니다. 서비스에서 동기화해 다시 채우세요.
toast-sync-details = 자세히
toast-mpv-added = 줄을 추가했습니다. 사용하려면 mpv를 다시 시작하세요
toast-mpv-on = mpv는 이미 설정되어 있습니다. 열려 있었다면 다시 시작하세요
toast-mpv-set = mpv 설정에 이 옵션이 이미 있으며, 꺼져 있거나 한 프로필에만 적용됩니다. 그대로 두었습니다
toast-mpv-failed = mpv 설정을 읽거나 변경할 수 없습니다
toast-players-saved = 미디어 플레이어를 저장했습니다

# discord
toast-discord-application-saved = Application ID를 저장했습니다
toast-discord-application-removed = Application ID를 삭제했습니다. 상태는 Teto의 애플리케이션 아래에 표시됩니다
