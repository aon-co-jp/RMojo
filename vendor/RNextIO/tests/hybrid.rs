use http_body_util::{BodyExt, Full};
use hyper::{
    Request, Response,
    body::Bytes,
    client::conn::{http1, http2},
};
use hyper_util::rt::{TokioExecutor, TokioIo};
use rnextio::{Http, Shards, serve};
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn hybrid() {
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        let pool = Shards::new(1, 4).unwrap();
        for proto in [Http::H1, Http::H2] {
            let (a, b) = tokio::io::duplex(65536);
            let workers = pool.clone();
            let server = tokio::spawn(serve(a, proto, move |req| {
                let workers = workers.clone();
                async move {
                    let bytes = req.into_body().collect().await.unwrap().to_bytes();
                    let result = workers
                        .run(0, move || async move {
                            let s = compio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
                            s.send_to(bytes.to_vec(), s.local_addr().unwrap())
                                .await
                                .0
                                .unwrap();
                            let compio::BufResult(n, buf) =
                                s.recv_from(Vec::with_capacity(128)).await;
                            assert_eq!(n.unwrap().0, buf.len());
                            buf
                        })
                        .await
                        .unwrap();
                    Ok(Response::new(Full::new(Bytes::from(result))))
                }
            }));
            let req = Request::post("http://localhost/graphql")
                .header("host", "localhost")
                .body(Full::new(Bytes::from_static(b"{__typename}")))
                .unwrap();
            let response = match proto {
                Http::H1 => {
                    let (mut tx, conn) = http1::handshake(TokioIo::new(b)).await.unwrap();
                    tokio::spawn(conn);
                    tx.send_request(req).await.unwrap()
                }
                Http::H2 => {
                    let (mut tx, conn) = http2::handshake(TokioExecutor::new(), TokioIo::new(b))
                        .await
                        .unwrap();
                    tokio::spawn(conn);
                    tx.send_request(req).await.unwrap()
                }
            };
            assert_eq!(
                &response.into_body().collect().await.unwrap().to_bytes()[..],
                b"{__typename}"
            );
            server.abort();
        }
    })
    .await
    .unwrap()
}
