#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use std::path::PathBuf;



fn main() -> eframe::Result<(), eframe::Error> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([600.0, 500.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Labelm8",
        options,
        Box::new(|_cc| Box::<Labelm8App>::default()),
        
    )

}

#[derive(PartialEq)]
enum AppState {
    SelectFile,
    ConfigureColumns,
    Labeling,
    Finished,
    Error(String),
}

// Main Data
struct Labelm8App {
    state: AppState,
    source_path: Option<PathBuf>,
    num_buckets: usize,
    headers: Vec<String>,
    column_selection: Vec<bool>,
    data: Vec<String>,
    labels: Vec<Option<usize>>,
    current_index: usize,
    label_names: [String; 9]
}

impl Default for Labelm8App {
    fn default() -> Self {
        Self {
            state: AppState::SelectFile,
            source_path: None,
            num_buckets: 2,
            headers: Vec::new(),
            column_selection: Vec::new(),
            data: Vec::new(),
            labels: Vec::new(),
            current_index: 0,
            label_names: [String::from("1"), String::from("2"), String::from("3"), String::from("4"), String::from("5"), String::from("6"), String::from("7"), String::from("8"), String::from("9")]
        }
    }
}




impl eframe::App for Labelm8App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            match &self.state {
                AppState::SelectFile => self.render_select_file_ui(ui),
                AppState::ConfigureColumns => self.render_configure_columns_ui(ui),
                AppState::Labeling => self.render_labeling_ui(ui, ctx),
                AppState::Finished => self.render_finished_ui(ui),
                AppState::Error(msg) => self.render_error_ui(ui, msg.clone()),
            }
        });
    }
}

impl Labelm8App {
    // Renders the initial file selection screen
    fn render_select_file_ui(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.heading("Data Selection");
            ui.add_space(20.0);

            if ui.button("Select CSV Data Source").clicked() {
                if let Some(path) = rfd::FileDialog::new().add_filter("CSV", &["csv"]).pick_file() {
                    self.source_path = Some(path);
                    if self.load_headers() {
                        self.state = AppState::ConfigureColumns;
                    }
                }
            }
        });
    }

    // Renders the column selection and bucket configuration screen
    fn render_configure_columns_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading("Configuration");

        ui.separator();

        //Column Selection
        ui.group(|ui| {
            ui.label("Select columns to display for each item:");
            ui.add_space(10.0);
            egui::ScrollArea::vertical().show(ui, |ui| {
                for (i, header) in self.headers.iter().enumerate() {
                    ui.checkbox(&mut self.column_selection[i], header);
                }
            });
        });
        ui.add_space(10.0);

        //Labeling Pattern
        ui.group(|ui| {
            ui.horizontal(|ui| {
                ui.label("Number of Labels(1-9):");
                ui.add(egui::Slider::new(&mut self.num_buckets, 1..=9));
            });
            ui.small("Labels will be bound to number keys 1 through 9.");
        });
        ui.add_space(10.0);

        ui.group(|ui| {
            ui.vertical(|ui| {
                ui.label("Label Names");
                for i in 0..self.num_buckets {
                    ui.add(egui::TextEdit::singleline(&mut self.label_names[i]));
                    ui.small(format!("Label {}", i+1));
                }
            });
            ui.add_space(10.0);
            ui.small("These will go in the label column of the output.");
        });
        ui.add_space(20.0);


        let at_least_one_column_selected = self.column_selection.iter().any(|&s| s);
        ui.set_enabled(at_least_one_column_selected);

        if ui.button("Start Labeling").clicked() {
            if self.prepare_labeling_data() {
                self.state = AppState::Labeling;
            }
        }
        if !at_least_one_column_selected {
            ui.label(egui::RichText::new("Please select at least one column.").color(egui::Color32::YELLOW));
        }
    }


    

    fn render_labeling_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        use std::time::{Duration, Instant};

        //GPT garbage to stop button spamming
        thread_local! {
            static LAST_PRESS: std::cell::RefCell<Option<Instant>> = std::cell::RefCell::new(None);
        }
        const DEBOUNCE: Duration = Duration::from_millis(150); // adjust as needed

        ctx.input(|i| {
            LAST_PRESS.with(|last_press| {
                let now = Instant::now();
                let mut last = last_press.borrow_mut();

                let ready = last.map_or(true, |t| now.duration_since(t) > DEBOUNCE);

                if ready {
                    let num_keys = [
                        egui::Key::Num1, egui::Key::Num2, egui::Key::Num3,
                        egui::Key::Num4, egui::Key::Num5, egui::Key::Num6,
                        egui::Key::Num7, egui::Key::Num8, egui::Key::Num9,
                    ];

                    for (idx, key) in (1..=9).zip(num_keys) {
                        if i.key_pressed(key) && idx <= self.num_buckets {
                            *last = Some(now);
                            self.labels[self.current_index] = Some(idx);
                            self.advance();
                            return; // stop processing for this frame
                        }
                    }

                    if i.key_pressed(egui::Key::Backspace) || i.key_pressed(egui::Key::Delete) {
                        *last = Some(now);
                        self.go_back();
                    }
                }
            });
        });


        //Main UI
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.2);
            ui.heading(format!(
                "Labeling Item {} of {}",
                self.current_index + 1,
                self.data.len()
            ));
            ui.add(egui::ProgressBar::new((self.current_index as f32) / (self.data.len() as f32))
                .text(format!("{:.0}% complete", (self.current_index as f32) / (self.data.len() as f32) * 100.0)));
            ui.add_space(20.0);

            // Display the current data item
            if let Some(item_text) = self.data.get(self.current_index) {
                ui.label(egui::RichText::new(item_text).size(24.0).monospace());
            }

            ui.add_space(20.0);
            ui.separator();
            ui.label(format!("Press a number (1-{}) to label.", self.num_buckets));

            for bucket_index in 0..self.num_buckets {
                ui.label(
                    format!("{}: {}", bucket_index + 1, self.label_names[bucket_index])
                );
            }

            ui.label("Press 'Delete' or 'Backspace' to go back.");
        });
    }



    // Final UI
    fn render_finished_ui(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.3);
            ui.heading("Finished Labeling");
            ui.label(format!("{} items have been labeled.", self.data.len()));
            ui.add_space(20.0);

            if ui.button("Save Results to CSV").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("CSV", &["csv"])
                    .set_file_name("labeled_output.csv")
                    .save_file()
                {
                    if let Err(e) = self.save_data(&path) {
                        self.state = AppState::Error(format!("Failed to save file: {}", e));
                    } else {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
        });
    }
    
    // Error UI
    fn render_error_ui(&mut self, ui: &mut egui::Ui, msg: String) {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.3);
            ui.label(egui::RichText::new("Error: ").color(egui::Color32::RED).size(24.0));
            ui.label(&msg);
            if ui.button("Start Over").clicked() {
                 *self = Self::default(); // Reset state
            }
        });
    }

    // Loads just the headers from the CSV file to populate the selection UI
    fn load_headers(&mut self) -> bool {
        if let Some(path) = &self.source_path {
            match csv::Reader::from_path(path) {
                Ok(mut reader) => {
                    match reader.headers() {
                        Ok(headers) => {
                            self.headers = headers.iter().map(String::from).collect();
                            self.column_selection = vec![false; self.headers.len()];
                            // Pre-select the first column as a sensible default
                            if !self.column_selection.is_empty() {
                                self.column_selection[0] = true;
                            }
                            true
                        }
                        Err(e) => {
                            self.state = AppState::Error(format!("Failed to read CSV headers: {}", e));
                            false
                        }
                    }
                }
                Err(e) => {
                    self.state = AppState::Error(format!("Failed to open file: {}", e));
                    false
                }
            }
        } else { false }
    }

    // Reads CSV and prepares data
    fn prepare_labeling_data(&mut self) -> bool {
        if let Some(path) = &self.source_path {
            match csv::Reader::from_path(path) {
                Ok(mut reader) => {
                    self.data.clear();
                    for result in reader.records() {
                        match result {
                            Ok(record) => {
                                let mut display_parts = Vec::new();
                                for (i, selected) in self.column_selection.iter().enumerate() {
                                    if *selected {
                                        if let Some(field) = record.get(i) {
                                            display_parts.push(format!("{}: {}", self.headers[i], field));
                                        }
                                    }
                                }
                                self.data.push(display_parts.join("\n"));
                            }
                            Err(e) => {
                                self.state = AppState::Error(format!("CSV parsing error: {}", e));
                                return false;
                            }
                        }
                    }
                    self.labels = vec![None; self.data.len()];
                    self.current_index = 0;
                    true
                }
                Err(e) => {
                    self.state = AppState::Error(format!("Failed to open file: {}", e));
                    false
                }
            }
        } else { false }
    }

    fn save_data(&self, output_path: &PathBuf) -> Result<(), Box<dyn std::error::Error>> {
        let source_path = self.source_path.as_ref().ok_or("Source path not set")?;
        
        let mut reader = csv::Reader::from_path(source_path)?;
        let mut writer = csv::Writer::from_path(output_path)?;

        let mut headers = reader.headers()?.clone();
        headers.push_field("label");
        writer.write_record(&headers)?;

        for (i, result) in reader.records().enumerate() {
            let mut record = result?;
            let label_str = self.labels[i]
                .map(|index| self.label_names[index - 1].clone())
                .unwrap_or_else(|| "".to_string());
            record.push_field(&label_str);
            writer.write_record(&record)?;
        }

        writer.flush()?;
        Ok(())
    }
    
    fn advance(&mut self) {
        if self.current_index < self.data.len() - 1 {
            self.current_index += 1;
        } else {
            self.state = AppState::Finished;
        }
    }
    
    fn go_back(&mut self) {
        if self.current_index > 0 {
            self.current_index -= 1;
            self.labels[self.current_index] = None;
        }
    }

}