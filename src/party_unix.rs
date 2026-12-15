
fn connect_room(base:&str,code:&str,token:&str)->Result<tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<TcpStream>>>{
 use tungstenite::client::IntoClientRequest;
 let mut url=Url::parse(base)?;
 let scheme=match url.scheme(){"https"=>"wss","http" if url.host_str().is_some_and(is_private_or_loopback_host)=>"ws",_=>bail!("Use HTTPS for remote party servers")};
 url.set_scheme(scheme).map_err(|_|anyhow::anyhow!("Invalid party URL"))?;
 url.set_path(&format!("{}/ws/parties/{code}",url.path().trim_end_matches('/')));
 let mut req=url.as_str().into_client_request()?;
 req.headers_mut().insert("Sec-WebSocket-Protocol",format!("bitchord.v1, bitchord.token.{token}").parse()?);
 let (mut ws,_)=tungstenite::client::connect_with_config(req,Some(tungstenite::protocol::WebSocketConfig::default().max_message_size(Some(512000))),0)?;
 let tcp=match ws.get_ref(){tungstenite::stream::MaybeTlsStream::Plain(s)=>s,tungstenite::stream::MaybeTlsStream::NativeTls(s)=>s.get_ref(),_=>bail!("Unknown party connection")};
 tcp.set_read_timeout(Some(Duration::from_millis(100)))?;
 tcp.set_write_timeout(Some(Duration::from_secs(5)))?;
 Ok(ws)
}
fn run_party_ws_loop(base:String,code:String,token:String,generation:u64,clock_origin:Instant,rx:Receiver<Value>,ev:crate::Events){
 use tungstenite::{Message,Error};
 let status=|state|ev.send(crate::Event::Party(PartyEvent::Connection(generation,state)));
 let mut delay=1;
 loop{
 if let Ok(mut ws)=connect_room(&base,&code,&token){
 status(PartyConnection::Live);delay=1;
 let mut next_ping=Instant::now();let mut burst=0;
 'live:loop{
 while let Some(v)=match rx.try_recv(){Ok(m)=>Some(m),Err(mpsc::TryRecvError::Empty)=>None,Err(mpsc::TryRecvError::Disconnected)=>{let _=ws.close(None);return}}{
 if ws.send(Message::text(v.to_string())).is_err(){break 'live}
 }
 if Instant::now()>=next_ping{
 let ping=json!({"type":"ping","clientMs":clock_origin.elapsed().as_millis() as u64});
 if ws.send(Message::text(ping.to_string())).is_err(){break}
 burst+=1;next_ping=Instant::now()+Duration::from_millis(if burst<4{300}else{15000});
 }
 match ws.read(){
 Ok(Message::Text(t))=>if let Ok(v)=serde_json::from_str(&t){dispatch_party_frame(generation,clock_origin.elapsed().as_millis() as u64,&v,&ev)},
 Ok(Message::Close(_))=>break,
 Ok(_)=>{},
 Err(Error::Io(e)) if matches!(e.kind(),std::io::ErrorKind::WouldBlock|std::io::ErrorKind::TimedOut)=>{},
 Err(_)=>break
 }
 }
 }
 status(PartyConnection::Connecting);
 if matches!(rx.recv_timeout(Duration::from_secs(delay)),Err(mpsc::RecvTimeoutError::Disconnected)){return}
 delay=(delay*2).min(20);
 }
}
