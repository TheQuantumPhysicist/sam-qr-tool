use super::{
    Artwork,
    style::{self, Style},
};
use std::fmt::Write;

// Takes the bare hex digits hex() already validated.
fn rgb(bare: &str) -> Result<String, &'static str> {
    let value = u32::from_str_radix(bare, 16).map_err(|_| "Invalid color")?;
    Ok([16, 8, 0]
        .map(|s| format!("{:.7}", f64::from((value >> s) & 255) / 255.))
        .join(" "))
}

impl Artwork {
    // Classic print output: solid ink (first gradient color) on paper, white when transparent.
    // Ink and paper as bare hex digits, white when the paper is transparent.
    fn print_colors(&self, style: &Style) -> Result<(String, String), &'static str> {
        let ink = style::hex(style.paint.color())?.to_owned();
        let paper = match &style.paper {
            Some(paper) => style::hex(paper)?.to_owned(),
            None => "#ffffff".into(),
        };
        Ok((ink, paper))
    }

    // PDF and EPS print classic codes; gradients, shapes, and logos stay SVG/PNG features.
    pub fn eps(&self, size: u32, style: &Style) -> Result<String, &'static str> {
        self.validate_size(size)?;
        let (ink, paper) = self.print_colors(style)?;
        let n = self.width();
        let mut out = format!(
            "%!PS-Adobe-3.0 EPSF-3.0\n%%BoundingBox: 0 0 {size} {size}\n%%LanguageLevel: 2\n%%EndComments\ngsave\n{size} {n} div dup scale\n{} setrgbcolor 0 0 {n} {n} rectfill\n{} setrgbcolor\n",
            rgb(&paper)?,
            rgb(&ink)?
        );
        for (x, y) in self.modules() {
            writeln!(out, "{x} {} 1 1 rectfill", n - 1 - y)
                .map_err(|_| "EPS serialization failed")?;
        }
        out.push_str("grestore\nshowpage\n%%EOF\n");
        Ok(out)
    }
    pub fn pdf(&self, size: u32, style: &Style) -> Result<String, &'static str> {
        self.validate_size(size)?;
        let (ink, paper) = self.print_colors(style)?;
        let n = self.width();
        let scale =
            f64::from(size) / f64::from(u32::try_from(n).map_err(|_| "Invalid matrix width")?);
        let mut stream = format!(
            "q\n{scale:.9} 0 0 {scale:.9} 0 0 cm\n{} rg 0 0 {n} {n} re f\n{} rg\n",
            rgb(&paper)?,
            rgb(&ink)?
        );
        for (x, y) in self.modules() {
            writeln!(stream, "{x} {} 1 1 re", n - 1 - y).map_err(|_| "PDF path failed")?;
        }
        stream.push_str("f\nQ\n");
        let mut pdf = String::from("%PDF-1.4\n");
        let mut offsets = Vec::new();
        for obj in [
            "<< /Type /Catalog /Pages 2 0 R >>".into(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
            format!(
                "<< /Type /Page /Parent 2 0 R /Resources << >> /MediaBox [0 0 {size} {size}] /Contents 4 0 R >>"
            ),
            format!("<< /Length {} >>\nstream\n{stream}endstream", stream.len()),
        ] {
            offsets.push(pdf.len());
            writeln!(pdf, "{} 0 obj\n{obj}\nendobj", offsets.len())
                .map_err(|_| "PDF object failed")?;
        }
        let xref = pdf.len();
        pdf.push_str("xref\n0 5\n0000000000 65535 f \n");
        for offset in offsets {
            writeln!(pdf, "{offset:010} 00000 n ").map_err(|_| "PDF offset failed")?;
        }
        write!(
            pdf,
            "trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n"
        )
        .map_err(|_| "PDF trailer failed")?;
        Ok(pdf)
    }
}
