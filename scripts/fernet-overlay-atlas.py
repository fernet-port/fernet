# Genera el atlas de glifos del overlay (JetBrains Mono SemiBold, OFL) a 20x36 por celda.
from PIL import Image, ImageDraw, ImageFont
W,H=20,36; BASE=27
f=ImageFont.truetype('/usr/share/fonts/truetype/jetbrains-mono/JetBrainsMono-SemiBold.ttf',30)
asc,desc=f.getmetrics()
rows=[]
sheet=Image.new('L',(W*16,H*6),0)
for i,code in enumerate(range(0x20,0x7F)):
    ch=chr(code)
    im=Image.new('L',(W,H),0); d=ImageDraw.Draw(im)
    adv=f.getlength(ch)
    x=(W-adv)/2
    d.text((x,BASE),ch,font=f,fill=255,anchor='ls')
    rows.append(bytes(im.getdata()))
    sheet.paste(im,((i%16)*W,(i//16)*H))
sheet.resize((W*16*2,H*6*2),Image.NEAREST).save('/tmp/atlas.png')
out=['//! FERNET: the overlay\'s glyphs, JetBrains Mono SemiBold (SIL Open Font','//! License 1.1, see licenses/JetBrainsMono-OFL.txt), rendered by','//! `atlas.py` at 20 x 36 pixels a cell: coverage, 0 to 255, rows top to bottom.','','pub(crate) const FINE_W: usize = 20;','pub(crate) const FINE_H: usize = 36;','','/// From 0x20 (space) to 0x7E (tilde).','pub(crate) static FINE: [[u8; FINE_W * FINE_H]; 95] = [']
for i,r in enumerate(rows):
    out.append('    ['+','.join(str(b) for b in r)+'], // '+repr(chr(0x20+i)))
out.append('];')
open('/home/claude/fernet/src/crates/larp-gpu/src/overlay/font_fine.rs','w').write('\n'.join(out)+'\n')
print(asc,desc)
