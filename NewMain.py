#icons from https://icomoon.io/app/#/select

from tkinter import *
from tkinter.filedialog import asksaveasfilename
from tkinter.filedialog import askopenfilename
import os

cwd = os.getcwd()

class start(object):

#setting initial values
	material = 'Poly'
	grid_size = 20.0
	canvas_width = 1920
	canvas_height = 1080
	scale = 1

	MATERIALS = {
	'P-substrate':  'lightYellow',
	'n-Well' : 'lightGreen',
	'n+' : 'green',
	'p+' : 'yellow',
	'Metal 1' : 'blue',
	'Poly' : 'red',
	'Contact':  'black',
	'cover': 'lightGrey',
	'input': 'lightPink',
	'output': 'Purple'
	}

#setting up buttons, frames, menus and canvas
	def __init__(self):
		self.root = Tk()
		self.root.title('Intergrated Circuit Layout Program')
#config settigs for grid to scale when window scales
		Grid.columnconfigure(self.root, 0, weight = 1)
		for y in range(1, 3):
			Grid.rowconfigure(self.root, y, weight = 1)	
		Grid.columnconfigure(self.root, 1, weight = 15)
		
		self.button_frame = Frame(self.root)
		self.button_frame.grid(row = 0, column = 0, columnspan = 4, sticky = N+E+S+W)

		self.file_edit_frame = LabelFrame(self.button_frame, text = 'File / Edit')
		self.file_edit_frame.grid(row = 0, column = 0, sticky = N+E+S+W)

		self.modes_frame = LabelFrame(self.button_frame, text = 'modes')
		self.modes_frame.grid(row = 0, column = 1, sticky = N+E+S+W)

		for x in range(2):
			Grid.columnconfigure(self.button_frame, x, weight =1)
		for x in range(6):
			Grid.columnconfigure(self.modes_frame, x, weight = 1)
		for x in range(11):
			Grid.columnconfigure(self.file_edit_frame, x, weight = 1)
			
#file/edit
		new_file_icon = PhotoImage(file = cwd + '/icons/new_file.png')
		self.new_file_button = Button(self.file_edit_frame, image = new_file_icon, command = self.new_file)
		self.new_file_button.grid(row = 0, column = 0, sticky = N+E+S+W)

		open_file_icon = PhotoImage(file = cwd + '/icons/open_file.png')
		self.open_file_button = Button(self.file_edit_frame, image = open_file_icon, command = self.open_file)
		self.open_file_button.grid(row = 0, column = 1, sticky = N+E+S+W)

		save_file_icon = PhotoImage(file = cwd +'/icons/save_file.png')
		self.save_file_button = Button(self.file_edit_frame , image = save_file_icon, command = self.save_file)
		self.save_file_button.grid(row = 0, column = 2, sticky = N+E+S+W)

		import_file_icon = PhotoImage(file = cwd + '/icons/import_file.png')
		self.import_file_button = Button(self.file_edit_frame, image = import_file_icon , command = self.import_file)
		self.import_file_button.grid(row = 0, column = 3, sticky  = N+E+S+W)

		cut_icon = PhotoImage(file = cwd + '/icons/cut.png')
		self.cut_button = Button(self.file_edit_frame, image = cut_icon, command = lambda: self.cut('<KeyPress event>'))
		self.cut_button.grid(row = 0, column = 4, sticky  = N+E+S+W)

		copy_icon = PhotoImage(file = cwd + '/icons/copy.png')
		self.copy_button = Button(self.file_edit_frame, image = copy_icon, command = lambda: self.copy('<KeyPress event>'))
		self.copy_button.grid(row = 0, column = 5, sticky  = N+E+S+W)

		paste_icon = PhotoImage(file = cwd + '/icons/paste.png')
		self.paste_button = Button(self.file_edit_frame, image = paste_icon, command = lambda: self.paste('<KeyPress event>'))
		self.paste_button.grid(row = 0, column = 6, sticky  = N+E+S+W)

		duplicate_icon = PhotoImage(file = cwd +'/icons/duplicate.png')
		self.duplicate_button = Button(self.file_edit_frame, image = duplicate_icon, command = lambda: self.duplicate('<KeyPress event>'))
		self.duplicate_button.grid(row = 0, column = 7, sticky  = N+E+S+W)

		zoom_in_icon = PhotoImage(file = cwd +'/icons/zoom_in.png')
		self.zoom_in_button = Button(self.file_edit_frame, image = zoom_in_icon, command = lambda: self.zoom(1.1))
		self.zoom_in_button.grid(row = 0, column = 8, sticky = N+E+S+W)

		zoom_out_icon = PhotoImage(file = cwd +'/icons/zoom_out.png')
		self.zoom_out_button = Button(self.file_edit_frame, image = zoom_out_icon, command = lambda: self.zoom(1/1.1))
		self.zoom_out_button.grid(row = 0, column = 9, sticky = N+E+S+W)

		delete_icon = PhotoImage(file = cwd + '/icons/delete.png')
		self.delete_button = Button(self.file_edit_frame, image = delete_icon, command = lambda: self.delete_selected('<KeyPress event>'))
		self.delete_button.grid(row = 0, column = 10, sticky  = N+E+S+W)

#modes
		self.select_button = Button(self.modes_frame, text = 'select(1)', command = lambda: self.activate_button(self.select_button, cursor = 'arrow', select_mode = True))
		self.select_button.grid(row=0, column=0, sticky = N+E+S+W)

		self.box_select_button = Button(self.modes_frame, text = 'box select(2)', command = lambda: self.activate_button(self.box_select_button, box_select_mode = True))
		self.box_select_button.grid(row=0, column=1, sticky = N+E+S+W)

		self.rect_button = Button(self.modes_frame, text = 'rect(3)', command = lambda: self.activate_button(self.rect_button, rect_mode = True))
		self.rect_button.grid(row=0, column=2, sticky = N+E+S+W)

		self.ruler_button = Button(self.modes_frame, text = 'ruler(4)', command = lambda: self.activate_button(self.ruler_button, ruler_mode = True))
		self.ruler_button.grid(row=0, column = 3, sticky = N+E+S+W)

		self.move_button = Button(self.modes_frame, text = 'move(5)', command = lambda: self.activate_button(self.move_button, cursor = 'hand2', move_mode = True))
		self.move_button.grid(row=0, column=4, sticky = N+E+S+W)

		self.snap_to_grid_button = Button(self.modes_frame, text = 'snap to grid(6)', command = self.snap_to_grid)
		self.snap_to_grid_button.grid(row=0, column=5, sticky = N+E+S+W)
#materials
		self.material_frame = LabelFrame(self.root, bg = 'darkgray', width = 150, height = 300, text = 'Materials')
		self.material_frame.grid(row = 1, column = 0, sticky = N+E+S+W)
		self.material_frame.grid_propagate(False)
		self.material_frame.rowconfigure(0, weight = 1)
		self.material_frame.columnconfigure(0, weight = 1)
		self.material_frame.columnconfigure(1, weight = 3)

		self.material_scrollbar = Scrollbar(self.material_frame)
		self.material_scrollbar.grid(row =0, column =2, sticky = N+S)

		self.material_list = Listbox(self.material_frame, yscrollcommand = self.material_scrollbar.set)
		for key in self.MATERIALS:
			self.material_list.insert(END, key)
		self.material_list_view_toggle = Listbox(self.material_frame, yscrollcommand = self.material_scrollbar.set)
		for i in range(len(self.MATERIALS)):
			self.material_list_view_toggle.insert(END, '(oo)')


		self.material_list.bind('<<ListboxSelect>>', self.select_material)
		self.material_list.grid(row = 0, column = 0, sticky = N+E+S+W)
		self.material_list.grid_propagate(False)
		self.material_scrollbar.config(command = self.material_list.yview)

		self.material_list_view_toggle.bind('<<ListboxSelect>>', self.toggle_material_view)
		self.material_list_view_toggle.grid(row = 0, column = 1, sticky = N+E+S+W)
		self.material_list_view_toggle.grid_propagate(False)
		self.material_scrollbar.config(command = self.material_list.yview)
#instances
		self.instance_frame = LabelFrame(self.root, bg = 'darkgray', width = 150, height = 300, text = 'Instance')
		self.instance_frame.grid(row = 2, column = 0, sticky = N+E+S+W)
		self.instance_frame.grid_propagate(False)
		self.instance_frame.grid_columnconfigure(0, weight = 1)
#canvas
		self.c_frame = Frame(self.root, width = 600, height = 600)		
		self.c_frame.grid(row =1, rowspan = 2, column = 1, sticky = N+E+S+W)
		self.c_frame.pack_propagate(0)

		self.c = Canvas(self.c_frame, bg='white', cursor='cross', scrollregion=(0,0,self.canvas_width,self.canvas_height))
		
		hbar=Scrollbar(self.c_frame,orient=HORIZONTAL)
		hbar.pack(side=BOTTOM,fill=X)
		hbar.config(command=self.c.xview)

		vbar=Scrollbar(self.c_frame,orient=VERTICAL)
		vbar.pack(side=RIGHT,fill=Y)
		vbar.config(command=self.c.yview)

		self.c.config(xscrollcommand=hbar.set, yscrollcommand=vbar.set)
		self.c.pack(side=LEFT,expand=True,fill=BOTH)

		self.setup()
		self.setup_keybindings()
		self.setup_menus()
		self.create_grid()
		self.root.mainloop()

#setting initial values
	def setup(self):
		self.start_x = None
		self.start_y = None
		self.select_on, self.box_select_on, self.rect_on, self.ruler_on, self.move_on, self.snap_to_grid_on = False,False,False,False,False,False 
		self.active_button = self.select_button
		self.activate_button(self.rect_button, rect_mode = True)
		self.list_of_instances = []
		self.clipboard = []
#setting keybiding up
	def setup_keybindings(self):
		self.root.bind('<Button-1>', lambda event: self.c.focus_set())
		self.c.bind('<Button-1>', self.click)
		self.c.bind('<B1-Motion>', self.motion)
		self.c.bind('<ButtonRelease-1>',self.release)
		self.c.bind('<Delete>', self.delete_selected)
		self.c.bind('<Control-MouseWheel>', self.ctrlScroll)
		self.c.bind('<Control-Button-4>',self.ctrlScroll)
		self.c.bind('<Control-Button-5>',self.ctrlScroll)
		self.c.bind('<MouseWheel>',lambda event: self.c.yview_scroll(int(-1*(event.delta/120)), "units"))
		self.c.bind('<Button-4>',lambda event: self.c.yview_scroll(int(-1), "units"))
		self.c.bind('<Button-5>',lambda event: self.c.yview_scroll(int(1), "units"))
		self.c.bind('<Left>',  lambda event: self.c.xview_scroll(-1, "units"))
		self.c.bind('<Right>', lambda event: self.c.xview_scroll( 1, "units"))
		self.c.bind('<Up>',    lambda event: self.c.yview_scroll(-1, "units"))
		self.c.bind('<Down>',  lambda event: self.c.yview_scroll( 1, "units")) 

		self.root.bind('1', lambda event: self.activate_button(self.select_button, cursor = 'arrow', select_mode = True))
		self.root.bind('2', lambda event: self.activate_button(self.box_select_button, box_select_mode = True))
		self.root.bind('3', lambda event: self.activate_button(self.rect_button, rect_mode = True))
		self.root.bind('4', lambda event: self.activate_button(self.ruler_button, ruler_mode = True))
		self.root.bind('5', lambda event: self.activate_button(self.move_button, cursor = 'hand2', move_mode = True))
		self.root.bind('6', lambda event: self.snap_to_grid())

		self.c.bind('<Control-x>', self.cut)
		self.c.bind('<Control-c>', self.copy)
		self.c.bind('<Control-v>', self.paste)
		self.c.bind('<Control-d>', self.duplicate)
#setup menus at the top of program
	def setup_menus(self):
		self.root_menu = Menu(self.root)
		self.root.config(menu = self.root_menu)

		self.file_menu = Menu(self.root_menu)
		self.root_menu.add_cascade(label = 'file', menu = self.file_menu)
		self.file_menu.add_command(label = 'new', command = self.new_file)
		self.file_menu.add_command(label = 'save', command = self.save_file)
		self.file_menu.add_command(label = 'open', command = self.open_file)
		self.file_menu.add_command(label = 'import', command = self.import_file)

		self.edit_menu = Menu(self.root_menu)
		self.root_menu.add_cascade(label = 'edit', menu = self.edit_menu)
		self.edit_menu.add_command(label = 'cut (Ctrl + x)', command = lambda: self.cut("<KeyPress event>"))
		self.edit_menu.add_command(label = 'copy (Ctrl + c)', command = lambda: self.copy("<KeyPress event>"))
		self.edit_menu.add_command(label = 'paste (Ctrl + v)', command = lambda: self.paste("<KeyPress event>"))
		self.edit_menu.add_command(label = 'duplicate (Ctrl + d)', command = lambda: self.duplicate("<KeyPress event>"))
		self.edit_menu.add_command(label = 'Zoom in (Crtl + MouseWheel)', command = lambda: self.zoom(1.1))
		self.edit_menu.add_command(label = 'Zoom out (Ctrl + MouseWheel)', command = lambda: self.zoom(1/1.1))
		self.edit_menu.add_command(label = 'delete (Del)', command = lambda: self.delete_selected("<KeyPress event>"))

		self.settings_menu = Menu(self.root_menu) 
		self.root_menu.add_cascade(label = 'settings', menu = self.settings_menu)
		self.settings_menu.add_command(label = 'canvas settings', command = self.resize_canvas_menu)
		self.settings_menu.add_command(label = 'refresh instances', command = self.refresh_instances)

# button functions
	def activate_button(self, some_button, cursor = 'cross', select_mode = False, box_select_mode = False, rect_mode = False, ruler_mode = False, move_mode = False):
		self.active_button.config(relief=RAISED)
		some_button.config(relief=SUNKEN)
		self.active_button = some_button
		self.select_on = select_mode
		self.box_select_on = box_select_mode
		self.rect_on = rect_mode
		self.ruler_on = ruler_mode
		self.move_on = move_mode
		self.c.config(cursor = cursor)

	def snap_to_grid(self):
		if self.snap_to_grid_on == False:
			self.snap_to_grid_button.config(relief=SUNKEN)
			self.snap_to_grid_on = True
		else:
			self.snap_to_grid_button.config(relief=RAISED)
			self.snap_to_grid_on = False	


	def select_material(self,event):
		self.material = self.material_list.get(self.material_list.curselection())

	def toggle_material_view(self,event):
		mat = self.material_list_view_toggle.curselection()
		for i in self.c.find_all():
			if (self.c.gettags(i)[0] != 'grid'):
				if (self.c.gettags(i)[5] == str(self.material_list.get(mat[0]))):
					self.tag_manager([i], locked_tag = 'locked')
				if (self.c.gettags(i)[7] == 'locked'):
					self.c.itemconfig(i, fill = '', outline = '', state = DISABLED) 		
				else:
					self.c.itemconfig(i, fill = self.MATERIALS[self.c.gettags(i)[5]], outline = 'black', state = NORMAL)

#key binded functions (mouse click, mouse move, mouse release and delete key)
	def click(self, event):
		self.start_x = self.c.canvasx(event.x)
		self.start_y = self.c.canvasy(event.y)

		if self.select_on:
			self.select(self.c.find_withtag(CURRENT))

		elif self.box_select_on:
			self.selected = self.c.create_rectangle(self.c.canvasx(event.x), self.c.canvasy(event.y), self.c.canvasx(event.x+1), self.c.canvasy(event.y+1), fill='', outline = 'red')

		elif self.rect_on:
			self.c.create_rectangle(self.c.canvasx(event.x), self.c.canvasy(event.y), self.c.canvasx(event.x+1), self.c.canvasy(event.y+1), fill= self.MATERIALS[self.material])
			self.tag_manager([self.c.find_all()[-1]], material_tag = str(self.material))

		elif self.ruler_on:
			self.c.create_line(self.c.canvasx(event.x), self.c.canvasy(event.y), self.c.canvasx(event.x+1), self.c.canvasy(event.y+1), fill= 'black', width= 5)
			self.tag_manager([self.c.find_all()[-1]])
			
		elif self.move_on:
			for i in self.c.find_withtag('selected'):
				self.selected = self.c.coords(i)
				self.tag_manager([i], 'selected', str(self.c.canvasx(event.x) - self.selected[0]), str(self.c.canvasy(event.y) - self.selected[1]), str(self.selected[2] - self.c.canvasx(event.x)), str(self.selected[3] - self.c.canvasy(event.y)))
				

	def motion(self, event):
		event.x, event.y = self.c.canvasx(event.x), self.c.canvasy(event.y)
		if self.snap_to_grid_on == True:
			[setattr(self, i, (self.grid_size * self.scale) * round(getattr(self, i)/ (self.grid_size * self.scale))) for i in ['start_x', 'start_y']]
			[setattr(event, i, (self.grid_size * self.scale) * round(getattr(event, i)/ (self.grid_size * self.scale))) for i in ['x','y']]

		if self.rect_on:
			self.c.coords(self.c.find_all()[-1], self.start_x, self.start_y, event.x, event.y)

		elif self.box_select_on:
			self.c.coords(self.selected, self.start_x, self.start_y, event.x, event.y)
		
		elif self.ruler_on:
			self.c.coords(self.c.find_all()[-1], self.start_x, self.start_y, event.x, event.y)

		elif self.move_on and self.snap_to_grid_on != True:
			for i in self.c.find_withtag('selected'):
				self.c.coords(i, event.x - float(self.c.gettags(i)[1]), event.y - float(self.c.gettags(i)[2]), event.x + float(self.c.gettags(i)[3]), event.y + float(self.c.gettags(i)[4]))
		elif self.move_on and self.snap_to_grid_on == True:
				for i in self.c.find_withtag('selected'):
					self.c.coords(i, (self.grid_size * self.scale) * round((event.x - float(self.c.gettags(i)[1]))/ (self.grid_size * self.scale)), (self.grid_size * self.scale) * round((event.y - float(self.c.gettags(i)[2]))/ (self.grid_size * self.scale)), (self.grid_size * self.scale) * round((event.x + float(self.c.gettags(i)[3]))/ (self.grid_size * self.scale)), (self.grid_size * self.scale) * round((event.y + float(self.c.gettags(i)[4]))/ (self.grid_size * self.scale)))

	def release(self, event):
		if self.box_select_on:
			box_selected = []
			for i in self.c.find_overlapping(self.start_x, self.start_y, self.c.canvasx(event.x), self.c.canvasy(event.y))[0:-1]:
				if not self.c.gettags(i):
					box_selected.append(i)
				elif  self.c.gettags(i)[0] != 'grid':
					if self.c.gettags(i)[7] != 'locked':
						box_selected.append(i)
			self.c.delete(self.selected)
			#del box_selected[-1]
			self.select(selected_list = tuple(box_selected))

		elif self.rect_on:
			if self.material == "cover":
				print("herllo")
				print(self.c.coords(self.c.find_all()[-1]))

				x1,y1,x2,y2 = self.c.coords(self.c.find_all()[-1])
				box_center = [x1+(x2-x1)/2,y1+(y2-y1)/2]
				print(box_center)

				
				ent1 = Entry(self.root)
				self.c.create_window(box_center,window=ent1)


			
		self.start_x, self.start_y = 0,0
		self.sort_layers()

	def delete_selected(self, _event = None):
		[self.c.delete(i) for i in self.c.find_withtag('selected')]
	
	def zoom(self, zoomVal):
		self.scale *= zoomVal
		self.create_grid()
		for i in self.c.find_all():
			if self.c.gettags(i)[0] != 'grid': 
				self.c.scale(i,0,0,zoomVal,zoomVal)
		self.sort_layers()

	def ctrlScroll (self, event):
		if (event.delta == -120 or event.num == 4):
			self.zoom(1/1.1)
		elif (event.delta == 120 or event.num == 5):
			self.zoom(1.1)


	def copy (self, event):
		del self.clipboard[:]
		for i in self.c.find_withtag('selected'):
			self.clipboard.append(self.c.coords(i) + [self.c.gettags(i)[5]])

	def cut (self, event):
		del self.clipboard[:]
		for i in self.c.find_withtag('selected'):
			self.clipboard.append(self.c.coords(i) + [self.c.gettags(i)[5]])
			self.c.delete(i)

	def paste (self, event):
		item_ids = []
		for i in range(len(self.clipboard)):
			self.c.create_rectangle(self.clipboard[i][0] + self.grid_size, self.clipboard[i][1] + self.grid_size, self.clipboard[i][2] + self.grid_size, self.clipboard[i][3] + self.grid_size, fill= self.MATERIALS[self.clipboard[i][4]])
			self.tag_manager([self.c.find_all()[-1]], material_tag = str(self.clipboard[i][4]))
			item_ids.append(self.c.find_all()[-1])
		self.select(tuple(item_ids))

	def duplicate (self, event):
		self.copy(event)
		self.paste(event)

#creates grid, also resizes canvas and redraws grid when called from settings menu
	def create_grid(self):
		for i in self.c.find_withtag('grid'):
			self.c.delete(i)
		self.c.config(width = self.canvas_width * self.scale, height = self.canvas_height * self.scale, scrollregion = (0,0, self.canvas_width * self.scale, self.canvas_height * self.scale))
		for i in range(int(self.canvas_width / self.grid_size)):
			self.c.create_line(i*self.grid_size * self.scale, 0, i*self.grid_size * self.scale, self.canvas_height * self.scale,  width = 1,fill = 'gray', tag = 'grid', state = DISABLED )
		for i in range(int(self.canvas_height / self.grid_size)):
			self.c.create_line(0, i*self.grid_size * self.scale, self.canvas_width * self.scale, i*self.grid_size * self.scale, width =1, fill = 'gray', tag = 'grid', state = DISABLED)


#item organisation for selecting items and adding tags
	def select(self, selected_list = ()):
			for i in self.c.find_all():
				if self.c.type(i) == 'rectangle' and self.c.gettags(i)[7] != 'locked':
					self.c.itemconfig(i, outline = 'black')
				else:
					if self.c.type(i) != 'rectangle' and self.c.gettags(i)[0] != 'grid':
						self.c.itemconfig(i, fill = 'black')

			for i in self.c.find_withtag('selected'):
				self.tag_manager([i])

			for i in selected_list:
				if self.c.gettags(i)[6] != '':
					for i in self.c.find_withtag(self.c.gettags(i)[6]):
						selected_list += (i,)					

			for i in selected_list:
				if self.c.type(i) == 'rectangle':
					self.c.itemconfig(i, outline = 'red')
				elif self.c.type(i) == 'line':
					self.c.itemconfig(i, fill = 'red')
				self.tag_manager([i], selected_tag = 'selected')

	def tag_manager(self, item_list = [], selected_tag = '', x1offest = '', y1offset = '', x2offset = '', y2offset = '', material_tag = '', instance_tag = '', locked_tag = ''):
		for i in item_list:
			if self.c.gettags(i) == ():
				self.c.itemconfig(i, tags = ('','','','','','','','',''))
				
			tag_list = (selected_tag, x1offest, y1offset, x2offset, y2offset)

			if self.c.gettags(i)[5] == '':
				tag_list += (material_tag,)
			else:
				tag_list += (self.c.gettags(i)[5],)

			if self.c.gettags(i)[6] == '':
				tag_list += (instance_tag,)
			else:
				tag_list += (self.c.gettags(i)[6],)

			if locked_tag == 'locked':
				if self.c.gettags(i)[7] == 'locked':
					tag_list = tag_list + ('',)
				else:
					tag_list = tag_list + ('locked',)
			else:
				tag_list = tag_list + (self.c.gettags(i)[7],)

			
			self.c.itemconfig(i, tags = tag_list)
			#print(self.c.gettags(i))

	def sort_layers(self):
		[self.c.tag_raise(key) for key in self.MATERIALS]			

#calls above function to redraw canvas and grid with inputed values
	def  resize_canvas_menu(self):
		self.resize_window = Toplevel(self.root)
		self.resize_window.title('canvas size')

		self.text = Label(self.resize_window, text = 'width: ')
		self.text.grid(row=0, column=0)
		self.width_value = Entry(self.resize_window, bd=5)
		self.width_value.insert(0,self.canvas_width)
		self.width_value.grid(row = 0, column=1, columnspan=2)

		self.text = Label(self.resize_window, text = 'height: ')
		self.text.grid(row=1, column=0)
		self.height_value = Entry(self.resize_window, bd=5)
		self.height_value.insert(0,self.canvas_height)
		self.height_value.grid(row = 1, column=1, columnspan=2)

		self.text = Label(self.resize_window, text = 'grid size: ')
		self.text.grid(row=2, column=0)
		self.grid_size_value = Entry(self.resize_window, bd=5)
		self.grid_size_value.insert(0,str(self.grid_size))
		self.grid_size_value.grid(row = 2, column=1, columnspan=2)		

		self.resize_canvas_button = Button(self.resize_window, text = 'resize canvas', command = self.resize_canvas)
		self.resize_canvas_button.grid(row=3, column=1)

	def resize_canvas (self):
		self.canvas_width = float(self.width_value.get())
		self.canvas_height = float(self.height_value.get())
		self.grid_size = float(self.grid_size_value.get())
		self.create_grid()

	def new_file(self):
		start()

	def save_file(self):
		self.filename = asksaveasfilename(defaultextension = '.txt', filetypes = [('text(.txt)','.txt')])

		if self.filename:
			f = open(self.filename, 'w')			
			f.write(str(self.canvas_height) + '\n' + str(self.canvas_width) + '\n' + str(self.grid_size) + '\n' + str(self.scale) + '\n')

			for i in self.c.find_all():
				if self.c.gettags(i)[0] != 'grid':
					coordsss =[ round(i/self.scale) for i in self.c.coords(i)]
					f.write(str(coordsss) + str(self.c.gettags(i)[5]) + '\n')
			f.close()

	def open_file(self):
		self.filename = askopenfilename()
		[self.c.delete(i) for i in self.c.find_all()]
		
		if self.filename:
			f = open(self.filename, 'r')
			content = [x.strip() for x in f.readlines()]
			self.canvas_height, self.canvas_width, self.grid_size, self.scale = [float(i) for i in content[0:4]]
			self.create_grid()

			for i in content[4:]:
				coordsss = i.split('[',1)[1].split(']',1)[0].split(', ')
				tagsss = i.split(']',1)[1]				

				self.c.create_rectangle(float(coordsss[0]) * self.scale, float(coordsss[1]) * self.scale, float(coordsss[2]) * self.scale, float(coordsss[3]) * self.scale, fill = self.MATERIALS[tagsss])
				self.tag_manager([self.c.find_all()[-1]], material_tag = tagsss)
		self.sort_layers()


	def import_file(self):
		self.filename = askopenfilename()

		if self.filename:
			f = open(self.filename, 'r')
			filenameee = str(self.filename).split('/')[-1].split('.')[0]

			if filenameee not in self.list_of_instances:

				self.list_of_instances.append(filenameee)
				self.list_of_instances.append(0)
				self.list_of_instances.append(self.filename)
				
				setattr(self, filenameee, [])		

				content = [x.strip() for x in f.readlines()]

				for i in content[4:]:
					coordsss = i.split('[',1)[1].split(']',1)[0].split(', ')
					tagsss = i.split(']',1)[1]	

					getattr(self, filenameee).append([coordsss, tagsss])

				instance_button = Button(self.instance_frame, text = filenameee , command = lambda: self.create_instance(filenameee))
				instance_button.grid(sticky = W + E)


	def create_instance(self, instancename):
		if instancename in self.list_of_instances:
			instance_number = self.list_of_instances[self.list_of_instances.index(instancename) + 1]
			self.list_of_instances[self.list_of_instances.index(instancename) + 1] += 1
			data = getattr(self,instancename)
			for i in range(len(data)):
				self.c.create_rectangle(float(data[i][0][0]) * self.scale, float(data[i][0][1]) * self.scale, float(data[i][0][2]) * self.scale, float(data[i][0][3]) * self.scale, fill = self.MATERIALS[data[i][1]])
				self.tag_manager([self.c.find_all()[-1]], material_tag = data[i][1], instance_tag = instancename + str(instance_number))
		self.sort_layers()

	def refresh_instances(self):
		for i in range(int(len(self.list_of_instances)/3)):

			instance_file_location = self.list_of_instances[(3*i)+2]
			f = open(instance_file_location, 'r')
			content = [x.strip() for x in f.readlines()]

			instance_name = self.list_of_instances[(3*i)]
			temp_file = instance_name + '_temp'
			setattr(self, temp_file, [])

			amount_of_instances = self.list_of_instances[(3*i)+1]
			
			for i in content[4:]:
				coordsss = i.split('[',1)[1].split(']',1)[0].split(', ')
				tagsss = i.split(']',1)[1]

				getattr(self, temp_file).append([coordsss, tagsss])

			temp_min_x, temp_min_y = self.find_top_left_corner_coords(getattr(self, temp_file))

			for i in range(amount_of_instances):
				data = []
				exact_instance = instance_name + str(i)
				for i in self.c.find_withtag(exact_instance):
					data.append([self.c.coords(i), self.c.gettags(i)[5]])

				min_x, min_y = self.find_top_left_corner_coords(data)

				for i in self.c.find_withtag(exact_instance):
					self.c.delete(i)

				new_data = getattr(self, temp_file)
				for i in range(len(new_data)):
					self.c.create_rectangle(float(int(new_data[i][0][0]) - temp_min_x + min_x) * self.scale, float(int(new_data[i][0][1]) - temp_min_y + min_y) * self.scale, float(int(new_data[i][0][2]) - temp_min_x + min_x) * self.scale, float(int(new_data[i][0][3]) - temp_min_y + min_y) * self.scale, fill = self.MATERIALS[new_data[i][1]])
					self.tag_manager([self.c.find_all()[-1]], material_tag = new_data[i][1], instance_tag = exact_instance)

			setattr(self, instance_name, getattr(self, temp_file))
		self.sort_layers()



	def find_top_left_corner_coords(self, data):
		minx = None
		miny = None
		for i in range(len(data)):

			if minx == None: minx = int(data[i][0][0])
			if miny == None: miny = int(data[i][0][1])

			if int(data[i][0][0]) < minx: minx = int(data[i][0][0])
			if int(data[i][0][2]) < minx: minx = int(data[i][0][2])
			
			if int(data[i][0][1]) < miny: miny = int(data[i][0][1])
			if int(data[i][0][3]) < miny: miny = int(data[i][0][3])
			
		return ((minx, miny))



if __name__ == '__main__':
	start()
