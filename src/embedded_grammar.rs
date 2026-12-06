//! Decode the build-embedded, already-linked Coleslaw [`ModuleGraph`].
//!
//! Build resolves and links the grammar closure once. Runtime reconstructs the
//! linked graph from a compact node blob — no package load, import map,
//! lockfile, or `Resolver::load_graph`.

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use uffda_runtime::codec::data::{DataDocument, DataLimits, DataNode};
use uffda_runtime::resolver::graph::{MemberKind, ModuleGraph, ModuleMember, ResolvedModule};
use uffda_runtime::resolver::ModuleDeclaration;
use uffda_runtime::text::RuntimeString;
use url::Url;

include!(concat!(env!("OUT_DIR"), "/languages.rs"));

/// Entry URL of the embedded Coleslaw language module (build-resolved).
pub fn embedded_entry_url() -> &'static str {
    ENTRY_URL
}

/// Declaration identities in the embedded resolved grammar closure.
pub fn embedded_declaration_urls() -> impl Iterator<Item = &'static str> {
    DECLARATION_URLS.iter().copied()
}

pub fn load_embedded_graph() -> Result<(Rc<ModuleGraph>, Url), String> {
    let entry = Url::parse(ENTRY_URL).map_err(|error| error.to_string())?;
    let modules = decode_graph(GRAPH_BLOB)?;
    Ok((
        Rc::new(ModuleGraph {
            entry: entry.clone(),
            modules,
        }),
        entry,
    ))
}

fn decode_graph(bytes: &[u8]) -> Result<HashMap<Url, ResolvedModule>, String> {
    let mut cursor = Cursor::new(bytes);
    let magic = cursor.bytes(4)?;
    if magic != b"CSLG" {
        return Err("embedded Coleslaw grammar blob has bad magic".into());
    }
    let version = cursor.u32()?;
    if version != 1 {
        return Err(format!(
            "embedded Coleslaw grammar blob version {version} is unsupported"
        ));
    }
    let _entry = cursor.string()?;
    let module_count = cursor.u32()? as usize;
    let mut modules = HashMap::with_capacity(module_count);
    for _ in 0..module_count {
        let url = Url::parse(&cursor.string()?).map_err(|error| error.to_string())?;
        let declaration = Rc::new(ModuleDeclaration {
            imports: decode_docs(&mut cursor)?,
            exports: decode_docs(&mut cursor)?,
            rules: decode_docs(&mut cursor)?,
            funcs: decode_docs(&mut cursor)?,
            decorators: decode_docs(&mut cursor)?,
        });
        let locals = decode_members(&mut cursor)?;
        let imports = decode_members(&mut cursor)?;
        let exports = decode_members(&mut cursor)?;
        let default = if cursor.u8()? != 0 {
            Some(decode_member(&mut cursor)?)
        } else {
            None
        };
        modules.insert(
            url,
            ResolvedModule {
                declaration,
                locals,
                imports,
                exports,
                default,
            },
        );
    }
    if !cursor.is_empty() {
        return Err("embedded Coleslaw grammar blob has trailing bytes".into());
    }
    Ok(modules)
}

fn decode_docs(cursor: &mut Cursor<'_>) -> Result<Vec<DataDocument>, String> {
    let count = cursor.u32()? as usize;
    let mut docs = Vec::with_capacity(count);
    for _ in 0..count {
        docs.push(decode_document(cursor)?);
    }
    Ok(docs)
}

fn decode_document(cursor: &mut Cursor<'_>) -> Result<DataDocument, String> {
    let node_count = cursor.u32()? as usize;
    let root = cursor.u32()? as usize;
    let mut nodes = Vec::with_capacity(node_count);
    for _ in 0..node_count {
        nodes.push(decode_node(cursor)?);
    }
    DataDocument::from_nodes(nodes, root, DataLimits::default()).map_err(|error| error.to_string())
}

fn decode_node(cursor: &mut Cursor<'_>) -> Result<DataNode, String> {
    match cursor.u8()? {
        0 => Ok(DataNode::Undefined),
        1 => Ok(DataNode::Null),
        2 => Ok(DataNode::Boolean(cursor.u8()? != 0)),
        3 => Ok(DataNode::Number(cursor.f64()?)),
        4 => {
            let bytes = cursor.bytes_len()?;
            let text = RuntimeString::from_wtf8(bytes).map_err(|error| error.to_string())?;
            Ok(DataNode::String(text.codec_text().clone()))
        }
        5 => {
            let count = cursor.u32()? as usize;
            let mut items = Vec::with_capacity(count);
            for _ in 0..count {
                items.push(cursor.u32()? as usize);
            }
            Ok(DataNode::Array(items))
        }
        6 => {
            let count = cursor.u32()? as usize;
            let mut entries = Vec::with_capacity(count);
            for _ in 0..count {
                let key = cursor.u32()? as usize;
                let value = cursor.u32()? as usize;
                entries.push((key, value));
            }
            Ok(DataNode::Object(entries))
        }
        tag => Err(format!("unknown embedded data node tag {tag}")),
    }
}

fn decode_members(cursor: &mut Cursor<'_>) -> Result<BTreeMap<String, ModuleMember>, String> {
    let count = cursor.u32()? as usize;
    let mut map = BTreeMap::new();
    for _ in 0..count {
        let name = cursor.string()?;
        let member = decode_member(cursor)?;
        map.insert(name, member);
    }
    Ok(map)
}

fn decode_member(cursor: &mut Cursor<'_>) -> Result<ModuleMember, String> {
    let module_url = Url::parse(&cursor.string()?).map_err(|error| error.to_string())?;
    let kind = match cursor.u8()? {
        0 => MemberKind::Rule,
        1 => MemberKind::Func,
        2 => MemberKind::Decorator,
        tag => return Err(format!("unknown member kind {tag}")),
    };
    let declaration_index = cursor.u32()? as usize;
    Ok(ModuleMember {
        module_url,
        kind,
        declaration_index,
    })
}

struct Cursor<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    fn is_empty(&self) -> bool {
        self.offset >= self.bytes.len()
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self
            .offset
            .checked_add(n)
            .ok_or_else(|| "embedded grammar blob overflow".to_string())?;
        if end > self.bytes.len() {
            return Err("embedded grammar blob truncated".into());
        }
        let slice = &self.bytes[self.offset..end];
        self.offset = end;
        Ok(slice)
    }

    fn bytes(&mut self, n: usize) -> Result<&'a [u8], String> {
        self.take(n)
    }

    fn bytes_len(&mut self) -> Result<&'a [u8], String> {
        let len = self.u32()? as usize;
        self.take(len)
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, String> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn f64(&mut self) -> Result<f64, String> {
        let bytes = self.take(8)?;
        Ok(f64::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]))
    }

    fn string(&mut self) -> Result<String, String> {
        let bytes = self.bytes_len()?;
        String::from_utf8(bytes.to_vec()).map_err(|error| error.to_string())
    }
}
