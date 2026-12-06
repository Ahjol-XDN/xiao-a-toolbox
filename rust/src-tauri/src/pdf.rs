//! PDF 合并 / 拆分（lopdf 实现，替代 electron 版的 pdf-lib）。
//!
//! 与 pdf:merge / pdf:split 的行为对齐：
//!   merge  — 按顺序拼接多个 PDF 的所有页
//!   split  — 按页码范围（1-based，闭区间）抽取子文档
//!
//! 实现说明：源文档的页字典通过间接引用指向 Contents/Resources，
//! 跨文档复制时必须递归内联（inline）这些引用，否则目标文档会出现悬空引用。
//! 这正是 pdf-lib copyPages 做的事，这里手工实现等价逻辑。

use lopdf::{Dictionary, Document, Object, ObjectId};

/// 递归内联文档中的间接引用（Reference → 其指向的对象），返回可直接放入
/// 目标文档的独立对象树。引用无法解析时降级为空字典，避免 panic。
fn inline(doc: &Document, obj: &Object) -> Object {
    match obj {
        Object::Reference(id) => match doc.get_object(*id) {
            Ok(inner) => inline(doc, inner),
            Err(_) => Object::Dictionary(Dictionary::new()),
        },
        Object::Array(arr) => Object::Array(arr.iter().map(|o| inline(doc, o)).collect()),
        Object::Dictionary(d) => {
            let mut new = Dictionary::new();
            for (k, v) in d.iter() {
                new.set(k.clone(), inline(doc, v));
            }
            Object::Dictionary(new)
        }
        other => other.clone(),
    }
}

/// 合并多个 PDF（pdf:merge）
pub fn merge(input_paths: &[String], output: &str) -> Result<(), String> {
    let mut merged = Document::new();
    let mut kids: Vec<ObjectId> = Vec::new();

    for path in input_paths {
        let doc = Document::load(path).map_err(|e| format!("打开 {} 失败：{}", path, e))?;
        // page_iter 按文档页序返回页对象号
        for page_id in doc.page_iter() {
            let page_obj = doc
                .get_object(page_id)
                .map_err(|e| format!("读取页面失败：{}", e))?;
            let indep = inline(&doc, page_obj);
            let new_id = merged.add_object(indep);
            kids.push(new_id);
        }
    }

    if kids.is_empty() {
        return Err("没有可合并的页面".into());
    }

    // 构建 Pages 节点并挂到 Catalog
    let mut pages_dict = Dictionary::new();
    pages_dict.set(b"Type".as_slice(), Object::Name(b"Pages".to_vec()));
    pages_dict.set(b"Count".as_slice(), Object::Integer(kids.len() as i64));
    pages_dict.set(
        b"Kids".as_slice(),
        Object::Array(kids.into_iter().map(Object::Reference).collect()),
    );
    let pages_id = merged.add_object(Object::Dictionary(pages_dict));

    match merged.catalog_mut() {
        Ok(catalog) => catalog.set(b"Pages".as_slice(), Object::Reference(pages_id)),
        Err(_) => {
            let mut catalog_dict = Dictionary::new();
            catalog_dict.set(b"Type".as_slice(), Object::Name(b"Catalog".to_vec()));
            catalog_dict.set(b"Pages".as_slice(), Object::Reference(pages_id));
            let _ = merged.add_object(Object::Dictionary(catalog_dict));
        }
    }

    merged
        .save(output)
        .map_err(|e| format!("保存合并结果失败：{}", e))?;
    Ok(())
}

/// 按页码范围拆分（pdf:split）
pub fn split(input: &str, output_dir: &str, ranges: &[(u32, u32)]) -> Result<Vec<String>, String> {
    let doc = Document::load(input).map_err(|e| format!("打开 {} 失败：{}", input, e))?;
    let total_pages = doc.get_pages().len() as u32;
    if total_pages == 0 {
        return Err("源 PDF 没有页面".into());
    }

    std::fs::create_dir_all(output_dir).map_err(|e| e.to_string())?;
    let mut results = Vec::new();

    for (i, (start, end)) in ranges.iter().enumerate() {
        let mut new_doc = Document::new();
        let s = (*start).max(1);
        let e = (*end).min(total_pages);

        let mut kids: Vec<ObjectId> = Vec::new();
        for p in s..=e {
            if let Some(page_id) = doc.get_pages().get(&p) {
                if let Ok(page_obj) = doc.get_object(*page_id) {
                    let indep = inline(&doc, page_obj);
                    let new_id = new_doc.add_object(indep);
                    kids.push(new_id);
                }
            }
        }

        if !kids.is_empty() {
            // 构建 Pages 树 + Catalog，输出才是可读的有效 PDF
            let mut pages_dict = Dictionary::new();
            pages_dict.set(b"Type".as_slice(), Object::Name(b"Pages".to_vec()));
            pages_dict.set(b"Count".as_slice(), Object::Integer(kids.len() as i64));
            pages_dict.set(
                b"Kids".as_slice(),
                Object::Array(kids.into_iter().map(Object::Reference).collect()),
            );
            let pages_id = new_doc.add_object(Object::Dictionary(pages_dict));

            let mut catalog = Dictionary::new();
            catalog.set(b"Type".as_slice(), Object::Name(b"Catalog".to_vec()));
            catalog.set(b"Pages".as_slice(), Object::Reference(pages_id));
            new_doc.add_object(Object::Dictionary(catalog));
        }

        let out_path = format!(
            "{}\\split_{}.pdf",
            output_dir.trim_end_matches('\\'),
            i + 1
        );
        new_doc
            .save(&out_path)
            .map_err(|e| format!("保存 split_{} 失败：{}", i + 1, e))?;
        results.push(out_path);
    }

    Ok(results)
}

// ── 集成测试：合并 / 拆分（lopdf 路径验证）────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{Dictionary, Object};

    fn make_test_pdf(path: &str, pages: usize) {
        let mut doc = Document::new();
        let mut kids = Vec::new();
        for _ in 0..pages {
            let mut page = Dictionary::new();
            page.set(b"Type".as_slice(), Object::Name(b"Page".to_vec()));
            page.set(
                b"MediaBox".as_slice(),
                Object::Array(vec![
                    Object::Integer(0),
                    Object::Integer(0),
                    Object::Integer(612),
                    Object::Integer(792),
                ]),
            );
            let id = doc.add_object(Object::Dictionary(page));
            kids.push(id);
        }
        let mut pages_dict = Dictionary::new();
        pages_dict.set(b"Type".as_slice(), Object::Name(b"Pages".to_vec()));
        pages_dict.set(b"Count".as_slice(), Object::Integer(kids.len() as i64));
        pages_dict.set(
            b"Kids".as_slice(),
            Object::Array(kids.into_iter().map(Object::Reference).collect()),
        );
        let pages_id = doc.add_object(Object::Dictionary(pages_dict));

        let mut catalog = Dictionary::new();
        catalog.set(b"Type".as_slice(), Object::Name(b"Catalog".to_vec()));
        catalog.set(b"Pages".as_slice(), Object::Reference(pages_id));
        doc.add_object(Object::Dictionary(catalog));

        doc.save(path).unwrap();
    }

    #[test]
    fn merge_two_pdfs() {
        let dir = std::env::temp_dir();
        let a = dir.join("pdf_test_a.pdf").to_string_lossy().into_owned();
        let b = dir.join("pdf_test_b.pdf").to_string_lossy().into_owned();
        let out = dir.join("pdf_test_merged.pdf").to_string_lossy().into_owned();
        make_test_pdf(&a, 2);
        make_test_pdf(&b, 3);

        merge(&[a.clone(), b.clone()], &out).unwrap();

        // 验证合并结果：3 + 2 = 5 页
        let merged = Document::load(&out).unwrap();
        assert_eq!(merged.get_pages().len(), 5);
        let _ = std::fs::remove_file(&a);
        let _ = std::fs::remove_file(&b);
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn split_by_ranges() {
        let dir = std::env::temp_dir();
        let src = dir.join("pdf_test_split_src.pdf").to_string_lossy().into_owned();
        let out_dir = dir.join("pdf_test_split_out").to_string_lossy().into_owned();
        make_test_pdf(&src, 6);

        let ranges = vec![(1u32, 2u32), (4u32, 6u32)];
        let results = split(&src, &out_dir, &ranges).unwrap();
        assert_eq!(results.len(), 2);

        let d1 = Document::load(&results[0]).unwrap();
        assert_eq!(d1.get_pages().len(), 2);
        let d2 = Document::load(&results[1]).unwrap();
        assert_eq!(d2.get_pages().len(), 3);

        let _ = std::fs::remove_file(&src);
        let _ = std::fs::remove_dir_all(&out_dir);
    }
}
