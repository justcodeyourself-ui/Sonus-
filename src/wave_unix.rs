use std::sync::{Arc,atomic::{AtomicBool,AtomicU32,Ordering}};
use cpal::{traits::{DeviceTrait,HostTrait,StreamTrait},SampleFormat,FromSample,SizedSample};
use rodio::mixer::{mixer,Mixer};
include!("output_common.rs");

fn label(d:&cpal::Device)->String{
 d.description().map(|v|v.name().to_string()).unwrap_or_else(|_|"System default".into())
}
pub fn devices()->Vec<(u32,String)>{
 cpal::default_host().output_devices().into_iter().flatten().enumerate().map(|(i,d)|(i as u32,label(&d))).collect()
}
#[derive(Default)]
struct Controls{balance:AtomicU32,skip:AtomicBool,failed:AtomicBool}
pub struct OutputStream{_device:cpal::Stream,mixer:Mixer,info:OutputInfo,ctl:Arc<Controls>}
impl OutputStream{
 pub fn mixer(&self)->&Mixer{&self.mixer}
 pub fn info(&self)->OutputInfo{self.info.clone()}
 pub fn is_invalidated(&self)->bool{self.ctl.failed.load(Ordering::Acquire)}
 pub fn generation(&self)->u32{u32::from(self.is_invalidated())}
 pub fn configure(&self,balance:f32,skip:bool){self.ctl.balance.store(balance.to_bits(),Ordering::Relaxed);self.ctl.skip.store(skip,Ordering::Relaxed)}
 pub fn open_with_options(name:&str,_req:OutputRequest)->anyhow::Result<Self>{
 let host=cpal::default_host();
 let device=if name.is_empty(){host.default_output_device()}else{host.output_devices()?.find(|d|label(d)==name)}.ok_or_else(||anyhow::anyhow!("No audio output found. Choose an available device in Settings."))?;
 let cfg=device.default_output_config()?;
 let fmt=cfg.sample_format();
 let conf=cfg.config();
 let ctl=Arc::new(Controls::default());
 let (mix,source)=mixer(2,conf.sample_rate);
 macro_rules! make{($t:ty)=>{build::<$t>(&device,&conf,source,ctl.clone())?}}
 let stream=match fmt{
 SampleFormat::F32=>make!(f32),SampleFormat::F64=>make!(f64),SampleFormat::I16=>make!(i16),SampleFormat::I24=>make!(cpal::I24),SampleFormat::I32=>make!(i32),SampleFormat::U16=>make!(u16),SampleFormat::U8=>make!(u8),_=>anyhow::bail!("Unsupported output sample format {fmt}")};
 stream.play()?;
 let info=OutputInfo{backend:cpal::default_host().id().name().into(),device_name:label(&device),sample_rate_hz:conf.sample_rate,bit_depth:if fmt==SampleFormat::I24{24}else{(fmt.sample_size()*8)as u8},container_bits:(fmt.sample_size()*8)as u8,is_float:fmt.is_float(),..Default::default()};
 Ok(Self{_device:stream,mixer:mix,info,ctl})
 }
}
fn build<T:SizedSample+FromSample<f32>>(d:&cpal::Device,c:&cpal::StreamConfig,mut input:impl Iterator<Item=f32>+Send+'static,ctl:Arc<Controls>)->anyhow::Result<cpal::Stream>{
 let channels=c.channels as usize;
 let fail=ctl.clone();let mut silence=Silence::default();
 Ok(d.build_output_stream(c,move |out:&mut [T],_:&cpal::OutputCallbackInfo|{
 let gain=stereo(f32::from_bits(ctl.balance.load(Ordering::Relaxed)));
 let skip=ctl.skip.load(Ordering::Relaxed);
 let mut budget=out.len()*2;
 for frame in out.chunks_exact_mut(channels){
 let [l,r]=loop{
 let Some(l)=input.next()else{break [0.,0.]};
 let pair=[l,input.next().unwrap_or(0.)];
 if budget==0||!silence.omit(pair,skip){break pair}budget-=1;
 };
 let l=(l*gain[0]).clamp(-1.,1.);let r=(r*gain[1]).clamp(-1.,1.);
 frame[0]=T::from_sample(if channels==1{(l+r)*0.5}else{l});
 if channels>1{frame[1]=T::from_sample(r);frame[2..].fill(T::from_sample(0.));}
 }
 },move|_|fail.failed.store(true,Ordering::Release),None)?)
}
