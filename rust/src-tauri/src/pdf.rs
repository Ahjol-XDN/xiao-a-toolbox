//! PDF 合并 / 拆分（lopdf 实现，替代 electron 版的 pdf-lib）。
//!
//! 与 pdf:merge / pdf:split 的行为对齐：
//!   merge  — 按顺序拼接多个 PDF 的所有页
//!   split  — 按页码范围（1-based，闭区间）抽取子文档

use lopdf::{Document, Object};

/// 合并多个 PDF（pdf:merge）
pub fn merge(input_paths: &[String], output: &str) -> Result<(), String> {
    let mut merged = Document::new();

    for path in input_paths {
        let doc = Document::load(path).map_err(|e| format!("打开 {} 失败：{}", path, e))?;
        // 页树遍历：按文档页序收集页对象（线性化遍历保证顺序）
        let mut stack: Vec<u64> = vec![doc.get_root()];
        let mut visited = std::collections::HashSet::new();
        while let Some(obj_num) = stack.pop() {
            if !visited.insert(obj_num) {
                continue;
            }
            match doc.get_object(obj_num) {
                Ok(Object::Dictionary(dict)) => {
                    if dict
                        .get(b"Type")
                        .and_then(|t| t.as_name())
                        .map(|n| n == b"Pages".as_slice())
                        == Some(true)
                    {
                        // Pages 节点：展开子节点与页
                        if let Some(kids) = dict.get(b"Kids").and_then(|k| k.as_array()) {
                            for kid in kids {
                                if let Some(n) = kid.as_reference().map(|r| r.0) {
                                    stack.push(n);
                                }
                            }
                        }
                    } else if dict
                        .get(b"Type")
                        .and_then(|t| t.as_name())
                        .map(|n| n == b"Page".as_slice())
                        == Some(true)
                    {
                        let cloned = Object::Dictionary(dict.clone());
                        merged.add_page(cloned);
                    }
                }
                _ => {}
            }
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
        let s = start.max(1);
        let e = end.min(total_pages);

        for p in s..=e {
            // get_pages 返回 BTreeMap<页码, 页对象号>，键即 1-based 页码
            if let Some(page_obj_num) = doc.get_pages().get(&p) {
                match doc.get_object(*page_obj_num) {
                    Ok(Object::Dictionary(dict)) => {
                        new_doc.add_page(Object::Dictionary(dict.clone()));
                    }
                    _ => {}
                }
            }
        }

        let out_path = format!("{}\\split_{}.pdf", output_dir.trim_end_matches('\\'), i + 1);
        new_doc
            .save(&out_path)
            .map_err(|e| format!("保存 split_{} 失败：{}", i + 1, e))?;
        results.push(out_path);
    }

    Ok(results)
}
