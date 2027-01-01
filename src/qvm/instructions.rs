use std::collections::{HashMap, HashSet};

// --- Instruction Definitions ---

#[derive(Debug, Clone)]
pub enum ComparisonOp {
    Equal,      // =
    NotEqual,   // !=
    LessThan,   // <
    GreaterThan,// >
    LessEqual,  // =<
    GreaterEqual,// >=
}

impl ComparisonOp {
    pub fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "=" => Ok(ComparisonOp::Equal),
            "!=" => Ok(ComparisonOp::NotEqual),
            "<" => Ok(ComparisonOp::LessThan),
            ">" => Ok(ComparisonOp::GreaterThan),
            "=<" => Ok(ComparisonOp::LessEqual),
            ">=" => Ok(ComparisonOp::GreaterEqual),
            _ => Err(format!("Unknown comparison operator: {}", s)),
        }
    }
}

#[derive(Debug, Clone)]
pub enum ArithmeticOp {
    Add,      // +
    Subtract, // -
    Multiply, // *
    Divide,   // /
}

impl ArithmeticOp {
    pub fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "+" => Ok(ArithmeticOp::Add),
            "-" => Ok(ArithmeticOp::Subtract),
            "*" => Ok(ArithmeticOp::Multiply),
            "/" => Ok(ArithmeticOp::Divide),
            _ => Err(format!("Unknown arithmetic operator: {}", s)),
        }
    }
}

// ============================================================
// GUI 控件类型
// ============================================================

#[derive(Debug, Clone)]
pub enum GuiWidget {
    /// 标签控件：显示纯文本
    Label { text: String },
    /// 按钮控件：点击后状态存入变量
    Button { label: String, var_name: String },
    /// 文本输入控件：用户输入内容存入变量
    TextInput { placeholder: String, var_name: String },
}

// ============================================================
// QB 指令枚举
// ============================================================

#[derive(Debug, Clone)]
pub enum Instruction {
    CreateStack(String),
    Push(String, (String, bool)),
    Pop(String),
    Out((String, bool)),
    PrintNewLine,
    DeleteStack(String),
    CallFunction(String),
    Arithmetic {
        stack: String,
        operator: ArithmeticOp,
        value: String,
    },
    ConditionalJump {
        left_stack: (String, bool),   // (名称, 是否为变量)
        right_stack: (String, bool),  // (名称, 是否为变量)
        op: ComparisonOp,
        target_func: String,
    },
    // --- 命令行参数识别：arg <stack> 将程序参数压入指定栈 ---
    Arg(String),
    // --- Host API: hcl <Module>.<Func> <Args...> ---
    HostCall {
        module: String,
        func: String,
        args: Vec<String>,
    },
    // --- Socket 网络指令 ---
    Socket {
        stack: String,
        protocol: String,
        address: String,
        port: u16,
    },
    Send {
        stack: String,
    },
    Receive {
        stack: String,
    },
    Close {
        stack: String,
    },
    // --- GUI 指令：在 QB 脚本内创建 GUI 窗口 ---
    GuiCreate {
        title: String,
        widgets: Vec<GuiWidget>,
    },
    // --- 管道指令：从 stdin 读取内容并压入栈 ---
    /// source: "all" 表示按行读取所有 stdin 内容，"type" 表示将整个 stdin 作为一段文本
    Pipe {
        source: String,
        stack: String,
    },
    // --- 等待用户输入指令 ---
    /// prompt_source: (提示内容, 是否为变量引用) — 若为变量引用则从对应栈获取提示文本
    /// stack: 目标栈名，用户输入的内容将压入此栈
    Input {
        prompt_source: (String, bool),
        stack: String,
    },
    // --- 文件操作指令 ---
    /// 文件读取：fle "path" @stack@ mode
    /// mode: "lne" 整个文件读成一个字符串（\n 转义为 \\n），"nle" 按行分割每行一帧
    FileRead {
        path: String,
        stack: String,
        mode: String,
    },
    /// 栈内容写回文件：fle wrt @stack@ "path" mode
    FileWrite {
        stack: String,
        path: String,
        mode: String,
    },
    /// 文件头部/尾部操作：fle wrt hed/tal rep/nre "path" <content>
    FileWriteAt {
        position: String,        // "hed" | "tal"
        action: String,          // "rep" | "nre"
        path: String,
        content: (String, bool), // (内容, 是否为变量)
    },
    // --- 共享内存指令 ---
    ShmCreate { size: String },
    ShmRead { stack: String },
    ShmWrite { stack: String },
    ShmDelete,

    // --- JSON 文件操作指令 ---
    JsonWrite {
        path: String,
        stack: Option<String>, // None = 自动检测唯一栈
    },
    /// jsn <file> rad "<path>" @stack@ — 从 JSON 文件按路径读取值压栈
    JsonRead {
        path: String,
        json_path: String,
        stack: String,
    },

    ClipboardRead { index: usize, stack: String },
    /// clp wrt <src> — 将栈顶 / 字面量写入剪贴板
    /// source: (内容, 是否为变量)
    ClipboardWrite { source: (String, bool) },

    // --- 动态库加载指令 ---
    /// ldl "path.so" / @var@ — 加载动态库，路径可以是字面量或变量引用
    /// path: (路径, 是否为变量)
    LoadLibrary { path: (String, bool) },
    /// lib run "func" @arg1@ @arg2@ — 调用已加载库中的函数
    /// func: (函数名, 是否为变量)；args: 每个参数 (内容, 是否为变量)
    LibCall {
        func: (String, bool),
        args: Vec<(String, bool)>,
    },
    Stop { target: (String, bool) },
    // --- 返回码指令 ---
    /// stp ret <code> — 终止当前函数并记录返回码（code 可为字面量或 @变量@）
    StopReturn { code: (String, bool) },
    /// rad ret "函数名" @stack@ — 把指定函数最近一次返回码压入栈
    ReadReturn { func: (String, bool), stack: String },
}

// ============================================================
// 调试器配置
// ============================================================

/// 调试器配置结构体
#[derive(Debug, Clone)]
pub struct DebugConfig {
    /// --debug 模式：每条指令执行前打印栈状态
    pub debug_mode: bool,
    /// --BreakPoint <line>：断点行号集合
    pub breakpoints: HashSet<usize>,
    /// --Step：单步执行模式
    pub single_step: bool,
    /// --PrintStack <stack_name>：要查看的栈变量名
    pub print_stack: Option<String>,
}

impl DebugConfig {
    pub fn new() -> Self {
        DebugConfig {
            debug_mode: false,
            breakpoints: HashSet::new(),
            single_step: false,
            print_stack: None,
        }
    }

    /// 启用调试模式
    pub fn enable_debug(&mut self) {
        self.debug_mode = true;
    }

    /// 添加断点行号
    pub fn add_breakpoint(&mut self, line: usize) {
        self.breakpoints.insert(line);
    }

    /// 启用单步执行
    pub fn enable_single_step(&mut self) {
        self.single_step = true;
    }

    /// 设置要查看的栈
    pub fn set_print_stack(&mut self, stack_name: String) {
        self.print_stack = Some(stack_name);
    }
}

impl Default for DebugConfig {
    fn default() -> Self {
        Self::new()
    }
}

pub struct Program {
    pub instructions: Vec<Instruction>,
    pub functions: HashMap<String, Vec<Instruction>>,
    /// 每条顶层指令对应的源文件行号
    pub instruction_line_numbers: Vec<usize>,
    /// 每个函数体中指令对应的源文件行号
    pub function_line_numbers: HashMap<String, Vec<usize>>,
    /// 每个函数最近一次执行的返回码（由 `stp ret` 写入，由 `rad ret` 读取）
    pub function_returns: HashMap<String, String>,
}
