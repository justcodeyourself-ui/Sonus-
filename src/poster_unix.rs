
pub fn render_poster_png(summary:&Summary,db:&Library,art_dir:&Path,story:Option<StoryKind>,out_path:&Path)->Result<()>{
 use ab_glyph::{Font,ScaleFont,FontArc,point};
 let font = [
     "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
     "/System/Library/Fonts/SFNS.ttf",
     "/System/Library/Fonts/Helvetica.ttc",
     "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
     "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
     "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Bold.ttf",
     "/usr/share/fonts/truetype/liberation2/LiberationSans-Bold.ttf",
     "/usr/share/fonts/liberation-sans-fonts/LiberationSans-Bold.ttf",
     "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
     "/usr/share/fonts/noto/NotoSans-Regular.ttf",
 ]
 .iter().find_map(|p|std::fs::read(p).ok().and_then(|v|FontArc::try_from_vec(v).ok())).context("Install DejaVu Sans to export posters")?;
 let mut img=image::RgbImage::from_fn(1080,1920,|x,y|{let k=(1.-((x as f32-900.).hypot(y as f32-120.)/1400.).min(1.)).powi(2);image::Rgb([(16.+136.*k)as u8,12,(18.+28.*k)as u8])});
 let white=[255,255,255];let red=[255,66,84];let gray=[198,194,200];
 for (i,&(id,_)) in summary.songs.iter().take(5).enumerate(){
 if let Some(k)=&db.tracks[id].cover && let Ok(im)=image::open(art_dir.join(k)){
 image::imageops::overlay(&mut img,&im.resize_to_fill(100,100,image::imageops::FilterType::Triangle).to_rgb8(),64,600+i as i64*128);
 }}
 let mut draw=|x:f32,y:f32,px:f32,w:f32,color:[u8;3],s:&str|{
 let f=font.as_scaled(px);let mut cursor=x;
 for ch in s.chars(){let id=f.glyph_id(ch);let advance=f.h_advance(id);if cursor+advance>x+w{break}
 if let Some(g)=font.outline_glyph(id.with_scale_and_position(px,point(cursor,y+f.ascent()))){
 let bb=g.px_bounds();g.draw(|a,b,v|{if let Some(p)=img.get_pixel_mut_checked((bb.min.x as i32+a as i32)as u32,(bb.min.y as i32+b as i32)as u32){for c in 0..3{p[c]=(p[c]as f32*(1.-v)+color[c]as f32*v)as u8}}});}
 cursor+=advance;
 }};
 draw(64.,90.,38.,950.,red,&format!("SONUS   /   REPLAY   {}",period_name(summary.period)));
 draw(64.,178.,48.,960.,white,&story_headline(summary,story.unwrap_or(StoryKind::Summary)));
 draw(64.,285.,110.,940.,white,&elapsed_text(summary.total));
 draw(64.,410.,34.,950.,gray,&format!("{} plays    {} active days    {} day streak",summary.total.starts,summary.days,summary.streak_days));
 draw(64.,520.,38.,880.,red,"TOP SONGS");
 for (i,&(id,count)) in summary.songs.iter().take(5).enumerate(){let t=&db.tracks[id];let y=602.+128.*i as f32;
 draw(190.,y,43.,820.,white,&format!("{}. {}",i+1,t.title));draw(190.,y+52.,31.,820.,gray,&format!("{}    {}",t.artist,elapsed_text(count)));}
 for (x,title,items) in [(64.,"ARTISTS",&summary.artists),(566.,"GENRES",&summary.genres)]{
 draw(x,1310.,38.,450.,red,title);
 for (i,(name,_)) in items.iter().take(5).enumerate(){draw(x,1390.+i as f32*58.,33.,445.,white,name)}
 }
 if let Some(bp)=&summary.best_part{draw(64.,1740.,34.,945.,white,&format!("Best part    {}   {:.0}%",bp.title,bp.share_pct));}
 draw(64.,1820.,30.,950.,red,"SONUS");img.save(out_path)?;Ok(())
}
