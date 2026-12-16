//! 邮件整理：操作服务器已读标记、回收站和恢复，逐账号串行执行。
use crate::mail::{Account,Item};
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq,Hash)]
pub enum Folder{#[default] Inbox,Trash}
#[derive(Clone,Debug,PartialEq,Eq)]
pub enum Action{Load,Read{uid:u32,seen:bool},ReadAll,Move{uid:u32}}
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Request{pub account:Account,pub folder:Folder,pub validity:Option<u32>,pub known:Vec<u32>,pub extra:Vec<(u32,u32)>,pub action:Action}
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Snapshot{pub validity:u32,pub entries:Vec<(u32,bool)>,pub items:Vec<Item>}
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Completed{pub request:Request,pub result:Result<Snapshot,String>}
