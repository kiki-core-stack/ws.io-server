use std::sync::{
    Arc,
    LazyLock,
};

use wsio_server::{
    connection::WsIoServerConnection,
    namespace::WsIoServerNamespace,
};

use crate::{
    libs::auth::{
        frontend::{
            require_authenticated_frontend_connection,
            start_authenticated_frontend_session,
        },
        realm::AuthRealm,
    },
    ws_io::WS_IO_SERVER,
};

// Constants/Statics
pub(crate) static ADMIN_FRONTEND: LazyLock<Arc<WsIoServerNamespace>> = LazyLock::new(|| {
    WS_IO_SERVER
        .new_namespace_builder("/admin-frontend")
        .on_connect(on_connect)
        .with_middleware(middleware)
        .register()
        .expect("failed to register the /admin-frontend namespace")
});

// Functions
async fn middleware(connection: Arc<WsIoServerConnection>) -> anyhow::Result<()> {
    require_authenticated_frontend_connection(&connection, AuthRealm::Admin).await
}

async fn on_connect(connection: Arc<WsIoServerConnection>) -> anyhow::Result<()> {
    start_authenticated_frontend_session(&connection, AuthRealm::Admin)
}
