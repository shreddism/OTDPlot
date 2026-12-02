use std::collections::HashMap;
use std::time::{Duration, Instant};
use std::io::{Write, BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use color_eyre::Result;
use ratatui::{
    crossterm::{event::{self, Event, KeyCode}, 
    cursor::MoveTo,
    queue,
    style::{Color as CColor, Print, ResetColor, SetForegroundColor}
    },
    layout::Rect,
    DefaultTerminal,
};

const ARRAY_HISTORY: usize = 16;    // how long data stays
const X_WINDOW: [f64; 2] = [-160.0, 160.0];     // x and y window
const Y_WINDOW: [f64; 2] = [-100.0, 100.0];       // change to aspect ratio
const OTD_DAEMON_LOCATION: &str = "/home/user/OpenTabletDriver/bin/OpenTabletDriver.Daemon";

fn main() -> Result<()> {
    color_eyre::install()?;
    let terminal = ratatui::init();
    let app_result = App::new().run(terminal);
    ratatui::restore();
    app_result
}

struct App {
}

const BITS: [[u8; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];

struct FastPlot {
    prev: HashMap<(u16, u16), (u8, usize)>,
    cur: HashMap<(u16, u16), (u8, usize)>,  
}

impl FastPlot {
    fn new() -> Self {
        Self { prev: HashMap::new(), cur: HashMap::new() }
    }

    fn reset(&mut self) {
        self.prev.clear();
        self.prev.clear();
    }

    fn update<W: Write>(
        &mut self,
        out: &mut W,
        series: &[(&[(f64, f64)], CColor)],
        cols: u16,
        rows: u16,
    ) -> std::io::Result<()> {
        self.cur.clear();
        self.cur.clear();
        let dw = cols as f64 * 2.0;
        let dh = rows as f64 * 4.0;
        for (i, (pts, _)) in series.iter().enumerate() {
            for &(x, y) in pts.iter() {
                if x < X_WINDOW[0] || x > X_WINDOW[1] || y < Y_WINDOW[0] || y > Y_WINDOW[1] {
                    continue;
                }
                let px = (((x - X_WINDOW[0]) / (X_WINDOW[1] - X_WINDOW[0])) * (dw - 1.0)) as usize;
                let py = (((Y_WINDOW[1] - y) / (Y_WINDOW[1] - Y_WINDOW[0])) * (dh - 1.0)) as usize;
                let key = ((px / 2) as u16, (py / 4) as u16);
                let entry = self.cur.entry(key).or_insert((0, i));
                if entry.1 != i {
                    *entry = (0, i); 
                }
                entry.0 |= BITS[py % 4][px % 2];
            }
        }

        for key in self.prev.keys() {
            if !self.cur.contains_key(key) {
                queue!(out, MoveTo(key.0, key.1), Print(' '))?;
            }
        }

        for (key, val) in &self.cur {
            if self.prev.get(key) != Some(val) {
                let glyph = char::from_u32(0x2800 + val.0 as u32).unwrap();
                queue!(out, MoveTo(key.0, key.1), SetForegroundColor(series[val.1].1), Print(glyph))?;
            }
        }

        queue!(out, ResetColor)?;
        out.flush()?;

        std::mem::swap(&mut self.prev, &mut self.cur);
        Ok(())
    }
}

impl App {
    fn new() -> Self {
        Self {
        }
    }

    fn run(self, mut terminal: DefaultTerminal) -> Result<()> {
        let (tx, rx) = mpsc::channel();
        let (tvx, rvx) = mpsc::channel();
        let (tax, rax) = mpsc::channel();
        let (tjx, rjx) = mpsc::channel();
        let (tsx, rsx) = mpsc::channel();
        let (tvy, rvy) = mpsc::channel();
        let (tay, ray) = mpsc::channel();
        let (tjy, rjy) = mpsc::channel();
        let (tsy, rsy) = mpsc::channel();

        thread::spawn(move || {

            let child = Command::new(OTD_DAEMON_LOCATION)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();

            let stdout = child.unwrap().stdout.take().expect("fail?");
            let reader = BufReader::new(stdout);

            thread::spawn(move || {
                for line in reader.lines()
                {
                    match line {
                        Ok(data) => { 
                            let mut identifier = data.clone();
                            if identifier.len() > 1  {
                                identifier = identifier[..2].to_string();

                                if identifier == "xx" {
                                    tx.send(identifier).unwrap();   
                                    continue;
                                }
                                else if identifier == "vx" {
                                    tx.send(identifier).unwrap();                 
                                    tvx.send(data[2..].to_string()).unwrap();
                                }
                                else if identifier == "ax" {
                                    tx.send(identifier).unwrap();
                                    tax.send(data[2..].to_string()).unwrap();
                                }
                                else if identifier == "jx" {
                                    tx.send(identifier).unwrap();
                                    tjx.send(data[2..].to_string()).unwrap();
                                }   
                                else if identifier == "sx" {
                                    tx.send(identifier).unwrap();
                                    tsx.send(data[2..].to_string()).unwrap();
                                }
                                else if identifier == "vy" {
                                    tx.send(identifier).unwrap();                 
                                    tvy.send(data[2..].to_string()).unwrap();
                                }
                                else if identifier == "ay" {
                                    tx.send(identifier).unwrap();
                                    tay.send(data[2..].to_string()).unwrap();
                                }
                                else if identifier == "jy" {
                                    tx.send(identifier).unwrap();
                                    tjy.send(data[2..].to_string()).unwrap();
                                }   
                                else if identifier == "sy" {
                                    tx.send(identifier).unwrap();
                                    tsy.send(data[2..].to_string()).unwrap();
                                }
                                else if identifier == "dd" {
                                    tx.send(identifier).unwrap();
                                }
                                else if identifier == "ii" {
                                    tx.send(identifier).unwrap();
                                }
                                else if identifier == "tt" {
                                    tx.send(identifier).unwrap();
                            }
                            }
                        }
                    Err(_) => todo!()
                    }
                }
            });   
        });

        let mut inputsens: f64 = 1.0;
        let mut vxinfo: f64 = -0.01;
        let mut axinfo: f64 = -0.01;
        let mut jxinfo: f64 = -0.01;
        let mut sxinfo: f64 = -0.01;
        let mut vyinfo: f64 = -0.01;
        let mut ayinfo: f64 = -0.01;
        let mut jyinfo: f64 = -0.01;
        let mut syinfo: f64 = -0.01;
        let mut arrayv: [(f64, f64); ARRAY_HISTORY] = [(0.0_f64, 0.0_f64); ARRAY_HISTORY];
        let mut arraya: [(f64, f64); ARRAY_HISTORY] = [(0.0_f64, 0.0_f64); ARRAY_HISTORY];
        let mut arrayj: [(f64, f64); ARRAY_HISTORY] = [(0.0_f64, 0.0_f64); ARRAY_HISTORY];
        let mut arrays: [(f64, f64); ARRAY_HISTORY] = [(0.0_f64, 0.0_f64); ARRAY_HISTORY];
        let zeropoint: [(f64, f64); 1] = [(0.0_f64, 0.0_f64); 1];
        let mut vdiv: f64 = 1.0;
        let mut adiv: f64 = 1.0;
        let mut jdiv: f64 = 1.0;
        let mut sdiv: f64 = 1.0;

        let mut plot = FastPlot::new();
        let (mut cols, mut rows) = ratatui::crossterm::terminal::size()?;

        let mut mode: u8 = 1;

        let mut quit: bool = false;
        self.redraw_static(&mut terminal, &mut plot, mode, inputsens)?;
        self.handle_event(&mut terminal, &mut plot, &mut cols, &mut rows, &mut mode, &mut quit, &mut inputsens, &mut vdiv, &mut adiv, &mut jdiv, &mut sdiv)?;
                
        loop {  
            let mut quit: bool = false;
            match rx.recv().unwrap() {
                val if val == "xx".to_string() => {
                    let mut index = ARRAY_HISTORY - 1;
                    
                    arrayv[0].0 = vxinfo / vdiv;
                    arraya[0].0 = axinfo / adiv;
                    arrayj[0].0 = jxinfo / jdiv;
                    arrays[0].0 = sxinfo / sdiv;
                    arrayv[0].1 = vyinfo / vdiv;
                    arraya[0].1 = ayinfo / adiv;
                    arrayj[0].1 = jyinfo / jdiv;
                    arrays[0].1 = syinfo / sdiv;
            
                        
                    while index > 0 {

                        arrayv[index].0 = arrayv[index - 1].0;
                        arraya[index].0 = arraya[index - 1].0;
                        arrayj[index].0 = arrayj[index - 1].0;
                        arrays[index].0 = arrays[index - 1].0;

                        arrayv[index].1 = arrayv[index - 1].1;
                        arraya[index].1 = arraya[index - 1].1;
                        arrayj[index].1 = arrayj[index - 1].1;
                        arrays[index].1 = arrays[index - 1].1;
                        index = index - 1;
                    }
                },
                val if val == "vx".to_string() => { Self::handle_recieve(&rvx, &mut vxinfo); },
                val if val == "ax".to_string() => { Self::handle_recieve(&rax, &mut axinfo); },
                val if val == "jx".to_string() => { Self::handle_recieve(&rjx, &mut jxinfo); },
                val if val == "sx".to_string() => { Self::handle_recieve(&rsx, &mut sxinfo); },
                val if val == "vy".to_string() => { Self::handle_recieve(&rvy, &mut vyinfo); },
                val if val == "ay".to_string() => { Self::handle_recieve(&ray, &mut ayinfo); },
                val if val == "jy".to_string() => { Self::handle_recieve(&rjy, &mut jyinfo); },
                val if val == "sy".to_string() => { Self::handle_recieve(&rsy, &mut syinfo); },
                val if val == "dd".to_string() => {                         // actually draw
                    let mut series: Vec<(&[(f64, f64)], CColor)> = Vec::with_capacity(5);
                    series.push((&zeropoint, CColor::White));
                    if mode % 2 > 0  { series.push((&arrayv, CColor::Yellow)); }
                    if mode % 4 > 1  { series.push((&arraya, CColor::Red)); }
                    if mode % 8 > 3  { series.push((&arrayj, CColor::Green)); }
                    if mode % 16 > 7 { series.push((&arrays, CColor::Blue)); }

                    plot.update(terminal.backend_mut(), &series, cols, rows.saturating_sub(1))?;

                    self.handle_event(&mut terminal, &mut plot, &mut cols, &mut rows, &mut mode, &mut quit, &mut inputsens, &mut vdiv, &mut adiv, &mut jdiv, &mut sdiv)?;

                },
                val if val == "ii".to_string() => {                             // take input without updating anything for async plugin
                    self.handle_event(&mut terminal, &mut plot, &mut cols, &mut rows, &mut mode, &mut quit, &mut inputsens, &mut vdiv, &mut adiv, &mut jdiv, &mut sdiv)?;
                },
                val if val == "tt".to_string() => {         // don't remember why lasttick matters, input?
                    let mut index = ARRAY_HISTORY - 1;
                    arrayv[0].0 = 0.0;
                    arrayv[0].1 = vyinfo / vdiv;
                    arraya[0].0 = 0.0;
                    arraya[0].1 = ayinfo / adiv;
                    arrayj[0].0 = 0.0;
                    arrayj[0].1 = jyinfo / jdiv;
                    arrays[0].0 = 0.0;
                    arrays[0].1 = syinfo / sdiv;
                        
                    while index > 0 {

                        arrayv[index].0 = index as f64 * -1.0;
                        arrayv[index].1 = arrayv[index - 1].1;
                        arraya[index].0 = index as f64 * -1.0;
                        arraya[index].1 = arraya[index - 1].1;
                        arrayj[index].0 = index as f64 * -1.0;
                        arrayj[index].1 = arrayj[index - 1].1;
                        arrays[index].0 = index as f64 * -1.0;
                        arrays[index].1 = arrays[index - 1].1;
                        index = index - 1;
                    }
                }
                _ => {},
            }
            
            if quit {
                let _kill = Command::new("pkill")
                                            .arg("-f")
                                            .arg("OpenTabletDriver.Daemon")
                                            .output()
                                            .unwrap();
                return Ok(());
            }
        }
    }

    fn handle_recieve(rec: &mpsc::Receiver<String>, info: &mut f64) {
        let check: f64 = match rec.recv().unwrap().trim().parse() {
            Ok(num) => num,
            Err(_) => 0.01,
        };
        *info = check;
    }

    fn redraw_static(&self, terminal: &mut DefaultTerminal, plot: &mut FastPlot, mode: u8, inputsens: f64) -> Result<()> {
        terminal.clear()?; 
        terminal.draw(|frame| {
            let area = frame.area();
            let label = Rect::new(0, area.height.saturating_sub(1), area.width, 1);
            let hint = match mode {
                0 => "Right/Left: change mode. Up/Down: input sensitivity.",
                1 => "V divisor: Up/Down.",
                2 => "A divisor: Up/Down.",
                4 => "J divisor: Up/Down.",
                8 => "S divisor: Up/Down.",
                _ => "",
            };
            frame.render_widget(
                ratatui::widgets::Paragraph::new(format!("[{}] sens {:.1} | {}", mode, inputsens, hint)),
                label,
            );
        })?;
        plot.reset();
        Ok(())
    }

    fn handle_event(&self, terminal: &mut DefaultTerminal, plot: &mut FastPlot, cols: &mut u16, rows: &mut u16, mode: &mut u8, quit: &mut bool, inputsens: &mut f64, vdiv: &mut f64,
                                                                                                          adiv: &mut f64,
                                                                                                          jdiv: &mut f64,
                                                                                                          sdiv: &mut f64) -> Result<()> 
    {  
        let tick_rate = Duration::from_nanos(1);
        let last_tick = Instant::now();  
        let timeout = tick_rate.saturating_sub(last_tick.elapsed());

        if event::poll(timeout)? {
            match event::read()? {
                Event::Key(key) => {
                    match key.code { 
                    KeyCode::Char('q') => {
                        *quit = true;
                        return Ok(());
                    },
                    KeyCode::Left => {
                        if *mode > 0 { *mode = *mode - 1 }
                        else { *mode = 15 };
                    },
                    KeyCode::Right => {
                        if *mode < 15 { *mode = *mode + 1 }
                        else { *mode = 0 };
                    },
                    KeyCode::Up => {
                        match *mode {
                            0 => { *inputsens = *inputsens + 0.1 },
                            1 => { *vdiv = *vdiv + *inputsens },
                            2 => { *adiv = *adiv + *inputsens },
                            4 => { *jdiv = *jdiv + *inputsens },
                            8 => { *sdiv = *sdiv + *inputsens },
                            _ => {},
                        }
                    },
                    KeyCode::Down => {
                        match *mode {
                            0 => { *inputsens = *inputsens - 0.1 },
                            1 => { *vdiv = *vdiv - *inputsens },
                            2 => { *adiv = *adiv - *inputsens },
                            4 => { *jdiv = *jdiv - *inputsens },
                            8 => { *sdiv = *sdiv - *inputsens },
                            _ => {},
                        }
                    },
                    _ => {},
                    }
                    self.redraw_static(terminal, plot, *mode, *inputsens)?;
                },
                Event::Resize(c, r) =>{
                    *cols = c; *rows = r;
                    self.redraw_static(terminal, plot, *mode, *inputsens)?;
                },
                _ => {},
            }
        }
        Ok(())
    }
}
