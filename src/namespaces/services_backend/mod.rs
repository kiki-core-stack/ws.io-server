use std::sync::{
    Arc,
    LazyLock,
};

use wsio_server::{
    connection::WsIoServerConnection,
    namespace::WsIoServerNamespace,
};

use crate::{
    libs::auth::service::{
        InternalService,
        authorize_service_connection,
    },
    ws_io::WS_IO_SERVER,
};

// Constants/Statics
pub(crate) static SERVICES_BACKEND: LazyLock<Arc<WsIoServerNamespace>> = LazyLock::new(|| {
    WS_IO_SERVER
        .new_namespace_builder("/services-backend")
        .on_connect(on_connect)
        .with_init_response(|connection, auth_key| {
            authorize_service_connection(connection, auth_key, InternalService::ServicesBackend)
        })
        .register()
        .expect("failed to register the /services-backend namespace")
});

// Functions
async fn on_connect(connection: Arc<WsIoServerConnection>) -> anyhow::Result<()> {
    tracing::debug!(namespace = "services-backend", connection_id = %connection.id(), "connected");
    Ok(())
}
